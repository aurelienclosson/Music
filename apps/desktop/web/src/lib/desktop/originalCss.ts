import raw from '../../app.css?raw';
import roles from '../design/tokens.css?raw';

// Seaow Music's own stylesheet, as plain CSS, for the interface editor: it opens with everything the interface
// is made of (the colour variables of both themes, the page, the glow behind the content, the animations)
// so that the user changes what they like. It is read from app.css itself, so it can never drift from it.

/** The top-level rules of a stylesheet, each with the comments that come before it. */
function topLevel(css: string): string[] {
	const items: string[] = [];
	let depth = 0;
	let start = 0;
	for (let i = 0; i < css.length; i++) {
		if (css.startsWith('/*', i)) {
			const end = css.indexOf('*/', i + 2);
			i = end < 0 ? css.length : end + 1;
		} else if (css[i] === '{') depth++;
		else if (css[i] === '}' && --depth === 0) {
			items.push(css.slice(start, i + 1).trim());
			start = i + 1;
		} else if (css[i] === ';' && depth === 0) {
			items.push(css.slice(start, i + 1).trim());
			start = i + 1;
		}
	}
	return items;
}

/** Tailwind's own directives mean nothing in a plain stylesheet: they are left out (the theme becomes `:root`). */
export function toPlainCss(source: string): string {
	return topLevel(source)
		.flatMap((item) => {
			const head = item.replace(/^(\s*\/\*[\s\S]*?\*\/)*\s*/, '');
			if (/^@(import|custom-variant|property|plugin|source|config)\b/.test(head)) return [];
			if (/^@theme\b/.test(head)) return [item.replace(/@theme[^{]*\{/, ':root {')];
			return [item];
		})
		.join('\n\n');
}

// The Seaow Design System colour roles come first: the variables below read them.
export const originalCss = toPlainCss(roles + '\n\n' + raw);
