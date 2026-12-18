/**
 * Shared layout math, DOM actions, and utility helpers for the NowPlaying player views.
 * Encapsulates mobile fused-capsule geometry, desktop split-queue sizing/persistence,
 * portal mounting, desktop focus management, and track-link sharing.
 */

import type { Track } from '#lib/shared/mock.ts';
import { trackUrl } from '#lib/shared/links.ts';
import { videoWindowShortcut } from '#lib/desktop/videoShortcuts.ts';

export const QUEUE_RATIO_KEY = 'seaow.nowPlayingQueueRatio';
export const DEFAULT_QUEUE_RATIO = 0.38;
export const MIN_QUEUE_PX = 290;
export const MIN_STAGE_PX = 380;
export const MAX_QUEUE_PX = 640;

export interface MobilePillCapsule {
	visible: boolean;
	fused: boolean;
	left: string;
	width: string;
}

/**
 * Liquid sliding/fusing capsule geometry for the Mobile bottom 3-tab pill (Penpot D07/N07 & D08/N08).
 * When Focus is active alongside Paroles or File d'attente, smoothly morphs into one seamless 2/3 capsule.
 */
export function computeMobilePillCapsule(
	mobileView: 'player' | 'next' | 'lyrics',
	focusMode: boolean
): MobilePillCapsule {
	const hasLyrics = mobileView === 'lyrics';
	const hasFocus = focusMode;
	const hasQueue = mobileView === 'next';
	if (hasLyrics && hasFocus) {
		return { visible: true, fused: true, left: '4px', width: 'calc(66.6667% - 5.333px)' };
	}
	if (hasFocus && hasQueue) {
		return { visible: true, fused: true, left: 'calc(33.3333% + 1.333px)', width: 'calc(66.6667% - 5.333px)' };
	}
	if (hasLyrics) {
		return { visible: true, fused: false, left: '4px', width: 'calc(33.3333% - 2.667px)' };
	}
	if (hasFocus) {
		return { visible: true, fused: false, left: 'calc(33.3333% + 1.333px)', width: 'calc(33.3333% - 2.667px)' };
	}
	if (hasQueue) {
		return { visible: true, fused: false, left: 'calc(66.6667% - 1.333px)', width: 'calc(33.3333% - 2.667px)' };
	}
	return { visible: false, fused: false, left: 'calc(33.3333% + 1.333px)', width: 'calc(33.3333% - 2.667px)' };
}

export interface DesktopPillCapsule {
	left: string;
	width: string;
	focusActive: boolean;
}

/**
 * Symmetric 1/3 sliding capsule geometry for the Desktop v3 Sanctuary & Focus 3-tab pill
 * (`Paroles · Focus · File d'attente`, Penpot N06 v3 & N07 v3).
 * Guarantees equal 1/3 column widths so `Focus` remains optically centered beneath `Pause`.
 */
export function computeDesktopPillCapsule(
	desktopTab: 'lyrics' | 'next',
	focusMode: boolean
): DesktopPillCapsule {
	if (focusMode) {
		return {
			left: 'calc(33.3333% + 1.333px)',
			width: 'calc(33.3333% - 2.667px)',
			focusActive: true
		};
	}
	if (desktopTab === 'lyrics') {
		return {
			left: '4px',
			width: 'calc(33.3333% - 2.667px)',
			focusActive: false
		};
	}
	return {
		left: 'calc(66.6667% - 1.333px)',
		width: 'calc(33.3333% - 2.667px)',
		focusActive: false
	};
}

export function loadInitialQueueRatio(): number {
	if (typeof localStorage === 'undefined') return DEFAULT_QUEUE_RATIO;
	const raw = Number(localStorage.getItem(QUEUE_RATIO_KEY));
	if (Number.isFinite(raw) && raw >= 0.18 && raw <= 0.6) return raw;
	return DEFAULT_QUEUE_RATIO;
}

export function saveQueueRatio(ratio: number): void {
	try {
		localStorage.setItem(QUEUE_RATIO_KEY, ratio.toFixed(4));
	} catch {
		// Ignore storage quota errors
	}
}

export function clampQueueWidth(px: number, containerWidth: number): number {
	const horizontalPad = 88; // md:px-8 (32px * 2) and the 24px resizer
	const available = Math.max(MIN_QUEUE_PX + MIN_STAGE_PX, containerWidth - horizontalPad);
	const maxAllowed = Math.max(MIN_QUEUE_PX, Math.min(MAX_QUEUE_PX, available - MIN_STAGE_PX));
	return Math.round(Math.min(maxAllowed, Math.max(MIN_QUEUE_PX, px)));
}

export function portal(node: HTMLElement) {
	document.body.appendChild(node);
	return {
		destroy() {
			node.remove();
		}
	};
}

export function desktopFocus(
	node: HTMLElement,
	opts: { mobile: boolean; closeFirst?: boolean } = { mobile: false, closeFirst: false }
) {
	if (opts.mobile) return;
	const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
	const originalPath = location.pathname;
	const frame = requestAnimationFrame(() => {
		if (!node.isConnected) return;
		const target = opts.closeFirst ? node.querySelector<HTMLElement>('[data-desktop-player-close]') : node;
		(target ?? node).focus({ preventScroll: true });
	});
	return {
		destroy() {
			cancelAnimationFrame(frame);
			const active = document.activeElement;
			if (!node.contains(active) && active !== document.body) return;
			requestAnimationFrame(() => {
				if (
					opener?.isConnected &&
					location.pathname === originalPath &&
					(document.activeElement === document.body || node.contains(document.activeElement))
				) {
					opener.focus({ preventScroll: true });
				}
			});
		}
	};
}

export async function shareTrackLink(
	cur: Track,
	onCopied: () => void,
	onCopyFailed: () => void
): Promise<void> {
	const url = trackUrl(cur.id);
	try {
		if (typeof navigator !== 'undefined' && typeof navigator.share === 'function') {
			await navigator.share({ title: cur.title, text: `${cur.title} — ${cur.artist}`, url });
			return;
		}
	} catch {}
	try {
		await navigator.clipboard.writeText(url);
		onCopied();
	} catch {
		onCopyFailed();
	}
}

export function notifyAndroidClipMode(active: boolean): void {
	if (typeof window === 'undefined') return;
	try { window.__SEAOW_ANDROID__?.setClipMode?.(active); } catch {}
}

export function notifyAndroidVideoFullscreen(fullscreen: boolean): void {
	if (typeof window === 'undefined') return;
	try { window.__SEAOW_ANDROID__?.setVideoFullscreen?.(fullscreen); } catch {}
}

export function resolveDesktopNowPlayingKey(
	e: KeyboardEvent,
	opts: {
		modalOrMenuOpen: boolean;
		videoFullscreen: boolean;
		videoFloating: boolean;
		videoShown: boolean;
		expanded: boolean;
		focusMode: boolean;
		carMode: boolean;
		hasCurrent: boolean;
	}
): 'exit-fullscreen' | 'exit-focus' | 'collapse' | 'toggle' | 'toggle-fullscreen' | null {
	if (e.defaultPrevented || e.repeat || e.isComposing || e.ctrlKey || e.metaKey || e.altKey || opts.modalOrMenuOpen) return null;
	const target = e.target as Element | null;
	if (target?.closest?.('input, textarea, select, [contenteditable]:not([contenteditable="false"])')) return null;
	if (e.key === 'Escape') {
		if (opts.videoFullscreen) return 'exit-fullscreen';
		if (opts.focusMode) return 'exit-focus';
		if (opts.expanded && !opts.carMode) return 'collapse';
		return null;
	}
	const action = videoWindowShortcut(e, { fullscreen: opts.videoFullscreen, mediaAvailable: opts.hasCurrent, qualityOpen: false });
	if (action === 'toggle' && opts.videoFullscreen && !opts.videoFloating) return 'toggle';
	if (action === 'fullscreen' && (opts.videoFullscreen || (opts.expanded && opts.videoShown && !opts.videoFloating))) {
		return 'toggle-fullscreen';
	}
	return null;
}

export function resolveRotationFullscreen(opts: {
	clipActive: boolean;
	isMobileLandscape: boolean;
	prevMobileLandscape: boolean;
	prevClipActive: boolean;
	videoFullscreen: boolean;
	autoFullscreenByRotation: boolean;
}): { nextAuto: boolean; command: 'enter' | 'exit' | null } {
	const enteredLandscape = opts.isMobileLandscape && !opts.prevMobileLandscape;
	const exitedLandscape = !opts.isMobileLandscape && opts.prevMobileLandscape;
	const enteredClip = opts.clipActive && !opts.prevClipActive;
	if (opts.clipActive && opts.isMobileLandscape && (enteredLandscape || enteredClip) && !opts.videoFullscreen) {
		return { nextAuto: true, command: 'enter' };
	}
	if (exitedLandscape && opts.videoFullscreen && opts.autoFullscreenByRotation) {
		return { nextAuto: false, command: 'exit' };
	}
	if (!opts.clipActive && opts.autoFullscreenByRotation) {
		return { nextAuto: false, command: null };
	}
	return { nextAuto: opts.autoFullscreenByRotation, command: null };
}
