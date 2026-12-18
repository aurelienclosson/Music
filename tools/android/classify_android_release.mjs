#!/usr/bin/env node
// Classifies repository changes for Android releases:
//   - "ui-only"         -> deploy via signed OTA UI bundle (build_ui_bundle + deploy_ui_bundle),
//                          requiring zero APK reinstall and zero Samsung Auto Blocker friction.
//   - "native-required" -> requires native AAB/APK store release (Samsung Galaxy Store / Google Play).
//   - "none"            -> no Android-impacting changes detected.

import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

const NATIVE_PREFIXES = [
	'core/',
	'apps/desktop/shell/',
	'apps/android/'
];

const UI_PREFIXES = [
	'apps/desktop/web/src/',
	'apps/desktop/web/static/'
];

const UI_ROOT_FILES = new Set([
	'apps/desktop/web/package.json',
	'apps/desktop/web/pnpm-lock.yaml',
	'apps/desktop/web/tsconfig.json',
	'apps/desktop/web/vite.config.ts',
	'apps/desktop/web/svelte.config.js',
	'apps/desktop/web/svelte.config.ts',
	'apps/desktop/web/svelte.config.mjs',
	'apps/desktop/web/scripts/externalizeInlineScripts.mjs',
	'apps/desktop/web/scripts/externalizeInlineScripts.d.ts'
]);

export function normalizeRepoPath(raw) {
	return String(raw ?? '').trim().replaceAll('\\', '/').replace(/^\.\//, '');
}

/**
 * Classifies a list of repository-relative changed paths for Android release routing.
 * @param {string[]} files
 */
export function classifyAndroidRelease(files) {
	const nativeFiles = [];
	const uiFiles = [];
	const ignoredFiles = [];

	for (const raw of files) {
		const file = normalizeRepoPath(raw);
		if (!file) continue;
		if (NATIVE_PREFIXES.some((prefix) => file.startsWith(prefix))) {
			// Desktop-only Rust modules do not require an Android native release.
			if (file.startsWith('apps/desktop/shell/src/desktop/') || file.startsWith('apps/desktop/shell/tauri.windows.') || file.startsWith('apps/desktop/shell/tauri.linux.') || file.startsWith('apps/desktop/shell/tauri.ptb.') || file.startsWith('apps/desktop/shell/tauri.canary.')) {
				ignoredFiles.push(file);
				continue;
			}
			// Android JVM tests alone do not ship in the APK.
			if (file.startsWith('apps/android/tests/')) {
				ignoredFiles.push(file);
				continue;
			}
			nativeFiles.push(file);
		} else if (UI_PREFIXES.some((prefix) => file.startsWith(prefix)) || UI_ROOT_FILES.has(file)) {
			// Desktop-only UI modules do not affect Android UI bundles if isolated.
			uiFiles.push(file);
		} else {
			ignoredFiles.push(file);
		}
	}

	if (nativeFiles.length > 0) {
		return {
			kind: 'native-required',
			channel: 'store-native',
			recommendation: 'Build store-compliant AAB/APK (Distribution=store) and publish to Samsung Galaxy Store & Google Play.',
			nativeFiles,
			uiFiles,
			ignoredFiles
		};
	}

	if (uiFiles.length > 0) {
		return {
			kind: 'ui-only',
			channel: 'ota-ui',
			recommendation: 'Publish signed OTA UI bundle (build_ui_bundle + deploy_ui_bundle) directly to music.seaow.com — zero APK reinstall, Auto Blocker stays enabled.',
			nativeFiles,
			uiFiles,
			ignoredFiles
		};
	}

	return {
		kind: 'none',
		channel: 'none',
		recommendation: 'No Android-impacting files changed; no Android release required.',
		nativeFiles,
		uiFiles,
		ignoredFiles
	};
}

function parseCliArgs(argv) {
	const args = { base: '', head: 'HEAD', files: [], json: false };
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i];
		if (arg === '--base' && argv[i + 1]) args.base = argv[++i];
		else if (arg === '--head' && argv[i + 1]) args.head = argv[++i];
		else if (arg === '--files' && argv[i + 1]) {
			args.files.push(...argv[++i].split(',').map((s) => s.trim()).filter(Boolean));
		} else if (arg === '--json') args.json = true;
	}
	return args;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const opts = parseCliArgs(process.argv.slice(2));
	let changed = opts.files;
	if (changed.length === 0) {
		const gitArgs = opts.base
			? ['diff', '--name-only', `${opts.base}...${opts.head}`]
			: ['status', '--porcelain=v1'];
		const out = execFileSync('git', gitArgs, { encoding: 'utf8' });
		changed = opts.base
			? out.split(/\r?\n/).filter(Boolean)
			: out.split(/\r?\n/).filter(Boolean).map((line) => line.slice(3).replace(/^.* -> /, ''));
	}
	const result = classifyAndroidRelease(changed);
	if (opts.json) {
		process.stdout.write(JSON.stringify(result, null, 2) + '\n');
	} else {
		console.log(`Release classification : ${result.kind}`);
		console.log(`Delivery channel       : ${result.channel}`);
		console.log(`Recommendation         : ${result.recommendation}`);
		console.log(`Counts                 : native=${result.nativeFiles.length}, ui=${result.uiFiles.length}, other=${result.ignoredFiles.length}`);
	}
}
