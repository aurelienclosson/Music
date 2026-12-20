/**
 * Shared Svelte 5 / TypeScript VM module loader and player fixture helper for web regression tests.
 *
 * Compiles `.ts` and `.svelte.ts` modules in-memory inside an isolated `node:vm` context with
 * explicit boundary mocks so tests remain hermetic and zero-network.
 */
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import vm from 'node:vm';
import ts from 'typescript';
import { compileModule } from 'svelte/compiler';

export const uiRoot = path.resolve(new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
export const repoRoot = path.resolve(uiRoot, '../../..');

export async function loadSvelteModule(relFromUi, mocks, extraGlobals = {}) {
	const abs = path.join(uiRoot, relFromUi);
	const source = await readFile(abs, 'utf8');
	const esm = ts.transpileModule(source, {
		compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
	}).outputText;
	const compiled = relFromUi.endsWith('.svelte.ts')
		? compileModule(esm, { filename: abs, generate: 'client' }).js.code
		: esm;

	const context = vm.createContext({
		console,
		TextEncoder,
		Uint8Array,
		Map,
		Set,
		Date,
		Math,
		Promise,
		setTimeout,
		clearTimeout,
		setInterval,
		clearInterval,
		...extraGlobals
	});

	const cache = new Map();
	const dynamicLinker = async (spec, referencing) => {
		const mod = await linker(spec, referencing);
		if (mod.status === 'linked') await mod.evaluate();
		return mod;
	};
	const linker = (spec, referencing) => {
		const resolvedAbs = !mocks[spec] && spec.startsWith('./') && spec.endsWith('.ts') && referencing?.identifier
			? path.resolve(path.dirname(referencing.identifier), spec)
			: null;
		const key = resolvedAbs ?? spec;
		if (cache.has(key)) return cache.get(key);
		const pending = (async () => {
			if (resolvedAbs) {
				const depSource = await readFile(resolvedAbs, 'utf8');
				const depEsm = ts.transpileModule(depSource, {
					compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext }
				}).outputText;
				const depCompiled = resolvedAbs.endsWith('.svelte.ts')
					? compileModule(depEsm, { filename: resolvedAbs, generate: 'client' }).js.code
					: depEsm;
				const depMod = new vm.SourceTextModule(depCompiled, {
					context,
					identifier: resolvedAbs,
					importModuleDynamically: dynamicLinker
				});
				await depMod.link(linker);
				return depMod;
			}
			const values = mocks[spec] ?? (spec.startsWith('svelte') ? await import(spec) : undefined);
			assert.ok(values, `Missing boundary mock "${spec}" for ${relFromUi}`);
			const mod = new vm.SyntheticModule(
				Object.keys(values),
				function () {
					for (const [k, v] of Object.entries(values)) this.setExport(k, v);
				},
				{ context, identifier: spec }
			);
			await mod.link(() => {
				throw new Error(`Unexpected nested link from ${spec}`);
			});
			await mod.evaluate();
			return mod;
		})();
		cache.set(key, pending);
		return pending;
	};

	const mod = new vm.SourceTextModule(compiled, {
		context,
		identifier: abs,
		importModuleDynamically: dynamicLinker
	});
	await mod.link(linker);
	await mod.evaluate();
	return mod.namespace;
}

export const mkTrack = (id, artist = 'Artist') => ({
	id,
	title: `Track ${id}`,
	artist,
	album: 'Album',
	duration: 180,
	hue: 10
});

export async function createPlayerFixture() {
	const store = new Map();
	const storage = {
		getItem: (k) => store.get(k) ?? null,
		setItem: (k, v) => store.set(k, v),
		removeItem: (k) => store.delete(k)
	};
	const ns = await loadSvelteModule(
		'src/lib/shared/player.svelte.ts',
		{
			'#lib/shared/audio.svelte.ts': { audio: { crossfade: false, quality: 'high' } },
			'#lib/shared/auth.svelte.ts': { auth: { allowed: true, epoch: 0, gate: null } },
			'#lib/shared/mock.ts': { demoQueue: [] },
			'#lib/shared/i18n.svelte.ts': { t: (k) => k },
			'#lib/shared/catalog.ts': { preloadTrackArtwork() {} },
			'#lib/shared/settings.ts': { inTauri: false, inMini: false, inVideo: false, isAndroid: false },
			'#lib/shared/toast.svelte.ts': { toast: { show() {} } },
			'#lib/shared/ui.svelte.ts': { ui: {} },
			'#lib/mobile/webAudioEngine.ts': { initWebAudioEngine() {}, webAudioHasTrack: () => true },
			'#lib/shared/events.ts': { listen: async () => () => {} },
			'@tauri-apps/api/core': { invoke: async () => undefined }
		},
		{
			localStorage: storage,
			sessionStorage: storage,
			setInterval: () => 1,
			clearInterval: () => {}
		}
	);
	return { player: ns.player, store };
}
