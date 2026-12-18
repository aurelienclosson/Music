#!/usr/bin/env node
// Cross-platform (Linux / macOS / Windows) builder for signed Seaow Music Android OTA UI bundles.
// Creates an immutable signed UI bundle without modifying the main repository UI build outputs.

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, '../..');
const UI_ROOT = path.join(REPO_ROOT, 'apps', 'desktop', 'web');

const ALLOWED_EXTENSIONS = new Set([
	'.html', '.js', '.mjs', '.css', '.json', '.png', '.jpg', '.jpeg',
	'.webp', '.svg', '.gif', '.ico', '.woff', '.woff2', '.ttf', '.otf', '.txt', '.avif'
]);
const RESERVED_WIN = /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i;
const MAX_FILE_BYTES = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES = 32 * 1024 * 1024;
const MAX_FILES = 256;

export function isValidUiAssetPath(rel) {
	if (!rel || rel.length > 240 || /[^\x00-\x7f]/.test(rel)) return false;
	for (const part of rel.split('/')) {
		if (!part || part.length > 100 || part === '.' || part === '..' || part.endsWith('.') || !/^[A-Za-z0-9_.-]+$/.test(part)) {
			return false;
		}
		if (RESERVED_WIN.test(part.split('.')[0])) return false;
	}
	return ALLOWED_EXTENSIONS.has(path.extname(rel).toLowerCase());
}

export function assertUiIdentity({ releaseId, sequence, uiVersion, minNativeVersionCode, maxNativeVersionCode }) {
	if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(releaseId)) throw new Error('Invalid UI releaseId.');
	if (!Number.isSafeInteger(sequence) || sequence <= 0) throw new Error('Invalid UI sequence.');
	if (!uiVersion || uiVersion.length > 64 || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/.test(uiVersion)) {
		throw new Error('Invalid UI semver version.');
	}
	if (!Number.isSafeInteger(minNativeVersionCode) || minNativeVersionCode < 1_000_000 ||
		!Number.isSafeInteger(maxNativeVersionCode) || minNativeVersionCode > maxNativeVersionCode) {
		throw new Error('Invalid native versionCode range (minimum 1000000 for V1).');
	}
}

function sha256File(filePath) {
	return createHash('sha256').update(fs.readFileSync(filePath)).digest('hex');
}

function walkFiles(baseDir) {
	const resolved = path.resolve(baseDir);
	if (!fs.existsSync(resolved) || !fs.statSync(resolved).isDirectory()) {
		throw new Error(`UI directory missing: ${resolved}`);
	}
	if (fs.lstatSync(resolved).isSymbolicLink()) {
		throw new Error('UI input directory cannot be a symlink.');
	}
	const out = [];
	const stack = [resolved];
	while (stack.length) {
		const dir = stack.pop();
		for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
			const full = path.join(dir, entry.name);
			if (entry.isSymbolicLink()) throw new Error(`Symlink forbidden in UI bundle: ${full}`);
			if (entry.isDirectory()) stack.push(full);
			else if (entry.isFile()) out.push(full);
		}
	}
	return out.sort();
}

export function packageStaticUiBuild({
	buildDir,
	outputDir,
	releaseId,
	sequence,
	uiVersion,
	minNativeVersionCode,
	maxNativeVersionCode,
	requiredCapabilities = ['seaow-ui-v1'],
	noSign = false,
	signingKeyPath = path.join(os.homedir(), '.seaow', 'Seaow Music', 'signing', 'android-ui', 'release.key'),
	tauriCliPath
}) {
	assertUiIdentity({ releaseId, sequence, uiVersion, minNativeVersionCode, maxNativeVersionCode });
	const normalizedCaps = [...new Set(requiredCapabilities.map((c) => String(c).trim()).filter(Boolean))];
	if (!normalizedCaps.length || normalizedCaps.some((c) => !/^[a-z0-9][a-z0-9-]{0,63}$/.test(c))) {
		throw new Error('Invalid requiredCapabilities entry.');
	}
	if (!normalizedCaps.includes('seaow-ui-v1')) normalizedCaps.unshift('seaow-ui-v1');
	const out = path.resolve(outputDir);
	if (fs.existsSync(out)) throw new Error(`Output directory already exists: ${out}`);
	const src = path.resolve(buildDir);
	if (out.startsWith(src + path.sep) || src.startsWith(out + path.sep) || src === out) {
		throw new Error('Output and input directories must be disjoint.');
	}
	fs.mkdirSync(path.join(out, 'bundle'), { recursive: true });

	const seen = new Set();
	const files = [];
	let totalSize = 0;

	for (const full of walkFiles(src)) {
		const rel = path.relative(src, full).replaceAll('\\', '/');
		if (!isValidUiAssetPath(rel) || rel.toLowerCase() === 'release-manifest.json' || seen.has(rel.toLowerCase())) {
			throw new Error(`Invalid, reserved, or duplicate UI asset path: ${rel}`);
		}
		seen.add(rel.toLowerCase());
		const stat = fs.statSync(full);
		if (stat.size > MAX_FILE_BYTES || files.length >= MAX_FILES) {
			throw new Error('UI bundle file count or single-file size limit exceeded.');
		}
		totalSize += stat.size;
		if (totalSize > MAX_TOTAL_BYTES) throw new Error('UI bundle total size limit exceeded.');

		if (rel === 'index.html') {
			const html = fs.readFileSync(full, 'utf8');
			if (/<script(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/i.test(html)) {
				throw new Error('Strict CSP violation: OTA UI index.html must not contain inline <script> tags.');
			}
		}

		const dst = path.join(out, 'bundle', rel);
		fs.mkdirSync(path.dirname(dst), { recursive: true });
		fs.copyFileSync(full, dst);
		const digest = sha256File(dst);
		files.push({ path: rel, size: stat.size, sha256: digest });
	}

	if (!files.some((f) => f.path === 'index.html' && f.size > 0)) {
		throw new Error('UI bundle requires a non-empty index.html.');
	}

	const manifest = {
		schema: 1,
		package: 'com.seaow.music',
		channel: 'android-ui-stable',
		releaseId,
		sequence,
		uiVersion,
		nativeApi: 1,
		minNativeVersionCode,
		maxNativeVersionCode,
		requiredCapabilities: normalizedCaps,
		assetOrigin: 'http://tauri.localhost',
		entry: 'index.html',
		files,
		totalSize
	};

	const manifestJson = JSON.stringify(manifest);
	const manifestPath = path.join(out, 'manifest.json');
	fs.writeFileSync(manifestPath, manifestJson, 'utf8');
	if (fs.statSync(manifestPath).size > 256 * 1024) {
		throw new Error('UI manifest exceeds 256 KiB limit.');
	}

	if (!noSign) {
		const cli = tauriCliPath ?? path.join(UI_ROOT, 'node_modules', '.bin', process.platform === 'win32' ? 'tauri.cmd' : 'tauri');
		if (!fs.existsSync(cli)) throw new Error(`Tauri CLI missing: ${cli}`);
		if (!fs.existsSync(signingKeyPath)) throw new Error(`UI signing key missing: ${signingKeyPath}`);
		if (!process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD) {
			throw new Error('TAURI_SIGNING_PRIVATE_KEY_PASSWORD must be set in environment to sign the UI manifest.');
		}
		const env = { ...process.env };
		delete env.TAURI_SIGNING_PRIVATE_KEY;
		delete env.TAURI_SIGNING_PRIVATE_KEY_PATH;
		const signArgs = ['signer', 'sign', '-f', signingKeyPath, manifestPath];
		if (process.platform === 'win32' && /\.(cmd|bat)$/i.test(cli)) {
			const tauriJs = path.join(path.dirname(cli), 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
			if (fs.existsSync(tauriJs)) {
				execFileSync(process.execPath, [tauriJs, ...signArgs], { env, stdio: 'pipe' });
			} else {
				execFileSync(cli, signArgs, { env, stdio: 'pipe', shell: true });
			}
		} else {
			execFileSync(cli, signArgs, { env, stdio: 'pipe' });
		}
		const signature = fs.readFileSync(`${manifestPath}.sig`, 'utf8').trim();
		const envelope = {
			manifestBase64: Buffer.from(manifestJson, 'utf8').toString('base64'),
			signature
		};
		fs.writeFileSync(path.join(out, 'latest.json'), JSON.stringify(envelope), 'utf8');
	}

	const receipt = {
		schema: 1,
		releaseId,
		sequence,
		signed: !noSign,
		manifestSha256: sha256File(manifestPath),
		fileCount: files.length,
		totalSize
	};
	fs.writeFileSync(path.join(out, 'build-receipt.json'), JSON.stringify(receipt, null, 2) + '\n', 'utf8');
	return receipt;
}

function parseArgs(argv) {
	const map = {};
	for (let i = 0; i < argv.length; i++) {
		const key = argv[i];
		if (key === '--no-sign') map.noSign = true;
		else if (key.startsWith('--') && argv[i + 1]) {
			map[key.slice(2)] = argv[++i];
		}
	}
	return map;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const args = parseArgs(process.argv.slice(2));
	const releaseId = args['release-id'];
	const sequence = Number(args.sequence);
	const uiVersion = args['ui-version'];
	const minNativeVersionCode = Number(args['min-native'] ?? 1_000_000);
	const maxNativeVersionCode = Number(args['max-native'] ?? 1_999_999);
	const requiredCapabilities = args['required-capabilities']
		? args['required-capabilities'].split(',').map((s) => s.trim()).filter(Boolean)
		: ['seaow-ui-v1'];
	const outputDir = args.output ?? path.join(REPO_ROOT, 'apps', 'android', 'uiout', releaseId ?? 'invalid');
	let buildDir = args['build-dir'];

	if (!buildDir) {
		const tmpCopy = fs.mkdtempSync(path.join(os.tmpdir(), 'seaow-ui-copy-'));
		try {
			for (const rel of ['src', 'static', 'package.json', 'pnpm-lock.yaml', 'tsconfig.json', 'vite.config.ts', 'scripts/externalizeInlineScripts.mjs', 'scripts/externalizeInlineScripts.d.ts']) {
				const from = path.join(UI_ROOT, rel);
				if (!fs.existsSync(from)) continue;
				const to = path.join(tmpCopy, rel);
				fs.mkdirSync(path.dirname(to), { recursive: true });
				fs.cpSync(from, to, { recursive: true });
			}
			fs.symlinkSync(path.join(UI_ROOT, 'node_modules'), path.join(tmpCopy, 'node_modules'), process.platform === 'win32' ? 'junction' : 'dir');
			const viteBin = path.join(UI_ROOT, 'node_modules', 'vite', 'bin', 'vite.js');
			if (!fs.existsSync(viteBin)) throw new Error(`Vite CLI missing: ${viteBin}`);
			execFileSync(process.execPath, [viteBin, 'build'], {
				cwd: tmpCopy,
				env: {
					...process.env,
					SEAOW_ANDROID_UI_RELEASE_ID: releaseId,
					SEAOW_ANDROID_UI_VERSION: uiVersion
				},
				stdio: 'inherit'
			});
			buildDir = path.join(tmpCopy, 'build');
			const receipt = packageStaticUiBuild({
				buildDir,
				outputDir,
				releaseId,
				sequence,
				uiVersion,
				minNativeVersionCode,
				maxNativeVersionCode,
				requiredCapabilities,
				noSign: Boolean(args.noSign),
				signingKeyPath: args['signing-key'],
				tauriCliPath: args['tauri-cli']
			});
			console.log(`Seaow Android UI release ${receipt.releaseId} built: ${receipt.fileCount} files (${receipt.totalSize} bytes), signed=${receipt.signed}`);
		} finally {
			fs.rmSync(tmpCopy, { recursive: true, force: true });
		}
	} else {
		const receipt = packageStaticUiBuild({
			buildDir,
			outputDir,
			releaseId,
			sequence,
			uiVersion,
			minNativeVersionCode,
			maxNativeVersionCode,
			requiredCapabilities,
			noSign: Boolean(args.noSign),
			signingKeyPath: args['signing-key'],
			tauriCliPath: args['tauri-cli']
		});
		console.log(`Seaow Android UI release ${receipt.releaseId} captured: ${receipt.fileCount} files (${receipt.totalSize} bytes), signed=${receipt.signed}`);
	}
}
