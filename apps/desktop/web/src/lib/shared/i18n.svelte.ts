// Interface language. French and English dictionaries live in ./i18n; French is the reference, and
// the English one must define every key (checked by the type system). Components call `t('key')`
// (reactive: they update when the language changes).

import { settings, type Settings } from '#lib/shared/settings.ts';
import { en } from '../i18n/en.ts';
import { fr, type Key } from '../i18n/fr.ts';

export type Locale = 'fr' | 'en';
export type { Key };

/** Keys that have a `.one` and a `.other` form, used with `tn`. */
export type PluralKey = Key extends infer K ? (K extends `${infer B}.one` ? B : never) : never;

export const locales: { id: Locale; label: string }[] = [
	{ id: 'en', label: 'English' },
	{ id: 'fr', label: 'Français' }
];

const dictionaries: Record<Locale, Record<Key, string>> = { fr, en };

const isLocale = (v: unknown): v is Locale => v === 'fr' || v === 'en';

class I18n {
	locale = $state<Locale>('en');

	/** Uses the saved language, or English by default when none was chosen. */
	init(saved: Settings) {
		let fallback: Locale = 'en';
		try {
			const webLang = localStorage.getItem('seaow_language') ?? localStorage.getItem('seaow:locale');
			if (isLocale(webLang)) fallback = webLang;
		} catch {}
		this.apply(isLocale(saved.locale) ? saved.locale : fallback);

		if (typeof window !== 'undefined') {
			window.addEventListener('message', (e) => {
				if (e.origin !== window.location.origin) return;
				if (e.data && e.data.type === 'seaow:lang' && isLocale(e.data.lang)) {
					this.apply(e.data.lang);
				}
			});
			window.addEventListener('storage', (e) => {
				if ((e.key === 'seaow_language' || e.key === 'seaow:locale') && isLocale(e.newValue)) {
					this.apply(e.newValue);
				}
			});
		}
	}

	set(locale: Locale) {
		this.apply(locale);
		void settings.save({ locale });
	}

	private apply(locale: Locale) {
		this.locale = locale;
		if (typeof document !== 'undefined') {
			document.documentElement.lang = locale;
		}
	}

	t(key: Key, params?: Record<string, string | number>): string {
		const text = dictionaries[this.locale][key] ?? fr[key];
		return params ? text.replace(/\{(\w+)\}/g, (m, name: string) => (name in params ? String(params[name]) : m)) : text;
	}

	/** Plural-aware lookup: `tn('x', 1)` reads `x.one`, any other count reads `x.other`; `{n}` is the count. */
	tn(base: PluralKey, n: number, params?: Record<string, string | number>): string {
		const one = this.locale === 'fr' ? n === 0 || n === 1 : n === 1;
		return this.t(`${base}.${one ? 'one' : 'other'}` as Key, { n: n.toLocaleString(this.locale), ...params });
	}
}

export const i18n = new I18n();
export const t = i18n.t.bind(i18n);
export const tn = i18n.tn.bind(i18n);
