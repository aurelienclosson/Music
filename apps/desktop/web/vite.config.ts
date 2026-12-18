import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, loadEnv } from 'vite';
import { strictCspAdapter } from './scripts/externalizeInlineScripts.mjs';

export default defineConfig(({ mode }) => {
	// A signed Android UI generation keeps the normal route base, but every
	// executable/static asset receives an immutable same-origin namespace.
	const environment = loadEnv(mode, '.', 'SEAOW_ANDROID_UI_');
	const uiReleaseId = environment.SEAOW_ANDROID_UI_RELEASE_ID;
	const uiVersion = environment.SEAOW_ANDROID_UI_VERSION;
	if (Boolean(uiReleaseId) !== Boolean(uiVersion)) {
		throw new Error('Android UI bundles require both a release ID and an interface version');
	}
	if (uiReleaseId && !/^[a-z0-9][a-z0-9-]{0,63}$/.test(uiReleaseId)) {
		throw new Error('Invalid Android UI release ID');
	}
	if (uiVersion && (uiVersion.length > 64 || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/.test(uiVersion))) {
		throw new Error('Invalid Android UI version');
	}

	const assetPrefix: '' | `http://${string}` = uiReleaseId ? `http://tauri.localhost/__ui/${uiReleaseId}` : '';

	return {
		plugins: [
			tailwindcss(),
			// Single-page app: Tauri serves the static build, there is no server.
			sveltekit({
				adapter: strictCspAdapter(adapter({ fallback: 'index.html' }), assetPrefix),
				paths: uiReleaseId ? { assets: assetPrefix } : undefined
			})
		],
		define: {
			'import.meta.env.VITE_SEAOW_ANDROID_UI_RELEASE_ID': JSON.stringify(uiReleaseId ?? 'embedded'),
			'import.meta.env.VITE_SEAOW_ANDROID_UI_VERSION': JSON.stringify(uiVersion ?? 'embedded')
		},
		clearScreen: false,
		server: { port: 5183, strictPort: true }
	};
});
