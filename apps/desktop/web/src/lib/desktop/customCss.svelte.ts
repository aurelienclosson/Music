import { originalCss } from '#lib/desktop/originalCss.ts';
import { publish } from '#lib/desktop/preview.ts';
import { inPreview, settings, type Settings } from '#lib/shared/settings.ts';

/** The longest stylesheet the settings file keeps (characters); the Rust side enforces the same. */
export const MAX_CSS = 100_000;

// The saved CSS lives in the settings file. A copy is kept in the webview's storage so that bootCss.js can
// apply it before the first paint, before the settings have been read.
const CACHE_KEY = 'seaow:css';
const STYLE_ID = 'seaow-custom-css';
const SAVE_AFTER_MS = 500;

/**
 * Strips remote resource loaders (`@import`, `url(...)`) and legacy script injection directives
 * so custom stylesheets cannot exfiltrate data or load untrusted origins.
 */
export function sanitizeCustomCss(input: string): string {
	if (typeof input !== 'string') return '';
	return input
		.slice(0, MAX_CSS)
		.replace(/@import\b[^;{}]*(?:;|$)/gi, '')
		.replace(/url\s*\([^)]*\)/gi, 'none')
		.replace(/expression\s*\([^)]*\)/gi, 'none')
		.replace(/behavior\s*:[^;{}]*(?:;|$)/gi, '')
		.replace(/-moz-binding\s*:[^;{}]*(?:;|$)/gi, '')
		.replace(/<\/style/gi, '');
}

/**
 * Puts a sanitized stylesheet on top of the interface's own. The element is moved to the end of the head
 * each time, so that it still comes after any stylesheet added since (the user's rules must win).
 */
export function applyCss(text: string) {
	const safe = sanitizeCustomCss(text);
	let el = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
	if (!safe.trim()) {
		el?.remove();
		return;
	}
	if (!el) {
		el = document.createElement('style');
		el.id = STYLE_ID;
	}
	el.textContent = safe;
	if (el.parentNode !== document.head || document.head.lastElementChild !== el) document.head.appendChild(el);
}

/** The user's own CSS: edited in the settings, applied as it is typed, and shown in the preview window. */
class CustomCss {
	text = $state('');
	private timer: ReturnType<typeof setTimeout> | undefined;

	init(saved: Settings) {
		// The preview window gets its CSS from the main window, not from its own demo settings.
		if (inPreview) return;
		this.text = sanitizeCustomCss(saved.customCss ?? '');
		this.apply();
	}

	/** Every keystroke shows at once; the file is written once typing pauses. The original CSS, unchanged, is the same as no CSS. */
	set(text: string) {
		const trimmed = text.trim() === originalCss.trim() ? '' : sanitizeCustomCss(text);
		this.text = trimmed;
		this.apply();
		clearTimeout(this.timer);
		this.timer = setTimeout(() => void settings.save({ customCss: this.text }), SAVE_AFTER_MS);
	}

	/** Back to Seaow Music's own look. */
	reset() {
		clearTimeout(this.timer);
		this.text = '';
		this.apply();
		void settings.save({ customCss: '' });
	}

	private apply() {
		applyCss(this.text);
		try {
			if (this.text) localStorage.setItem(CACHE_KEY, this.text);
			else localStorage.removeItem(CACHE_KEY);
		} catch {
			// no cache: the CSS shows once the settings are read
		}
		void publish({ css: this.text });
	}
}

export const customCss = new CustomCss();
