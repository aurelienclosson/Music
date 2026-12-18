// @ts-nocheck
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * Wraps a SvelteKit adapter so that after `adapt()` writes `build/index.html`, any inline
 * `<script>` blocks emitted by SvelteKit are extracted into external same-origin JS files
 * (`kitBoot.js`), ensuring strict `script-src 'self'` CSP compliance (zero inline scripts).
 */
export function strictCspAdapter(baseAdapter, assetBase) {
	return {
		...baseAdapter,
		name: `${baseAdapter.name}-strict-csp`,
		async adapt(builder) {
			await baseAdapter.adapt(builder);
			const buildDir = resolve(process.cwd(), 'build');
			const indexPath = resolve(buildDir, 'index.html');
			if (!existsSync(indexPath)) return;
			const html = readFileSync(indexPath, 'utf8');
			let count = 0;
			const updated = html.replace(/<script(?![^>]*\bsrc=)([^>]*)>([\s\S]*?)<\/script>/gi, (match, attrs, body) => {
				if (!body.trim()) return match;
				const filename = count === 0 ? 'kitBoot.js' : `kitBoot${count}.js`;
				count += 1;
				writeFileSync(resolve(buildDir, filename), body.trim() + '\n', 'utf8');
				const cleanAttrs = attrs.trim();
				const src = `${assetBase}/${filename}`;
				return cleanAttrs ? `<script ${cleanAttrs} src="${src}"></script>` : `<script src="${src}"></script>`;
			});
			if (/<script(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/i.test(updated)) {
				throw new Error('Strict CSP violation: inline <script> tag remained in build/index.html');
			}
			if (count > 0) {
				writeFileSync(indexPath, updated, 'utf8');
			}
		}
	};
}
