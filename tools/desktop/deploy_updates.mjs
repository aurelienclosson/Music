#!/usr/bin/env node
/**
 * Cross-platform (Linux / macOS / Windows) publisher for signed Seaow Music desktop updates.
 * Publishes Windows (`windows-x86_64`) and/or Linux (`linux-x86_64`) artifacts via atomic SSH/SCP
 * to the configured update origin (`music.seaow.com` / `cdn.seaow.com`) and updates
 * `updates/<channel>/latest.json` last, merging same-version platforms unless `--replace-platforms` is set.
 */

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
	ALLOWED_PUBLIC_HOSTS,
	publishUpdateFileViaSsh,
	resolvePublicOrigin
} from '../shared/publish_updates_ssh.mjs';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, '../..');
export const PUBLIC_ORIGIN = resolvePublicOrigin();
export const VALID_CHANNELS = ['release', 'beta', 'nightly', 'ptb', 'canary'];
const DEFAULT_NOTES = 'Mise à jour de maintenance et améliorations de performance.';
const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const SAFE_UPDATE_PATH_RE = /^updates\/(?:release|beta|nightly|ptb|canary)\/(?:[A-Za-z0-9._-]+\/)*[A-Za-z0-9._-]+$/;

export function sha256Bytes(buf) {
	return createHash('sha256').update(buf).digest('hex');
}

export function assertSafeDesktopR2Key(key, channel) {
	if (!VALID_CHANNELS.includes(channel)) {
		throw new Error(`Invalid desktop channel: ${channel}`);
	}
	const prefix = `updates/${channel}/`;
	if (typeof key !== 'string' || !key.startsWith(prefix)) {
		throw new Error(`Desktop publication cannot write outside ${prefix}: ${key}`);
	}
	if (key.includes('\\') || key.includes('%') || key.includes('//')) {
		throw new Error(`Unsafe desktop R2 key: ${key}`);
	}
	const segments = key.split('/');
	if (segments.some((seg) => !seg || seg === '.' || seg === '..' || seg.endsWith('.'))) {
		throw new Error(`Unsafe desktop R2 key segment: ${key}`);
	}
	if (!SAFE_UPDATE_PATH_RE.test(key)) {
		throw new Error(`Unsafe desktop R2 key path: ${key}`);
	}
	if (key === `${prefix}latest-${channel}.json`) {
		throw new Error(`Refusing legacy manifest key ${key}; must publish ${prefix}latest.json`);
	}
}

export function parseArgs(argv) {
	const out = {
		channel: 'ptb',
		notes: DEFAULT_NOTES,
		windowsOnly: false,
		linuxOnly: false,
		replacePlatforms: false,
		manifestOnly: false
	};
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i];
		if (arg === '--windows-only') {
			out.windowsOnly = true;
		} else if (arg === '--linux-only') {
			out.linuxOnly = true;
		} else if (arg === '--replace-platforms') {
			out.replacePlatforms = true;
		} else if (arg === '--manifest-only') {
			out.manifestOnly = true;
		} else if (
			arg === '--channel' ||
			arg === '--notes' ||
			arg === '--windows-dir' ||
			arg === '--linux-dir' ||
			arg === '--version'
		) {
			if (i + 1 >= argv.length) throw new Error(`Missing value for ${arg}`);
			const val = argv[++i];
			if (arg === '--channel') out.channel = val.toLowerCase();
			else if (arg === '--notes') out.notes = val;
			else if (arg === '--windows-dir') out.windowsDir = val;
			else if (arg === '--linux-dir') out.linuxDir = val;
			else if (arg === '--version') out.version = val;
		} else if (arg.startsWith('--channel=')) {
			out.channel = arg.slice('--channel='.length).toLowerCase();
		} else if (arg.startsWith('--notes=')) {
			out.notes = arg.slice('--notes='.length);
		} else if (arg.startsWith('--windows-dir=')) {
			out.windowsDir = arg.slice('--windows-dir='.length);
		} else if (arg.startsWith('--linux-dir=')) {
			out.linuxDir = arg.slice('--linux-dir='.length);
		} else if (arg.startsWith('--version=')) {
			out.version = arg.slice('--version='.length);
		} else {
			throw new Error(`Unknown option: ${arg}`);
		}
	}
	if (!VALID_CHANNELS.includes(out.channel)) {
		throw new Error(`Invalid channel: ${out.channel} (expected release, beta, nightly, ptb or canary)`);
	}
	if (out.windowsOnly && out.linuxOnly) {
		throw new Error('Cannot specify both --windows-only and --linux-only.');
	}
	return out;
}

export function readValidatedSignature(binaryPath, signaturePath = `${binaryPath}.sig`) {
	if (!fs.existsSync(binaryPath) || !fs.statSync(binaryPath).isFile() || fs.statSync(binaryPath).size === 0) {
		throw new Error(`Missing or empty desktop artifact: ${binaryPath}`);
	}
	if (!fs.existsSync(signaturePath) || !fs.statSync(signaturePath).isFile()) {
		throw new Error(`Missing signature: ${signaturePath}`);
	}
	const binStat = fs.statSync(binaryPath);
	const sigStat = fs.statSync(signaturePath);
	if (sigStat.size === 0 || sigStat.mtimeMs < binStat.mtimeMs) {
		throw new Error(`Empty signature or signature older than artifact: ${signaturePath}`);
	}
	const sigText = fs.readFileSync(signaturePath, 'utf8').trim();
	if (!sigText) {
		throw new Error(`Empty signature content: ${signaturePath}`);
	}
	return sigText;
}

export function resolveWindowsArtifacts({ repoRoot = REPO_ROOT, channel, version, windowsDir, required = false } = {}) {
	const binaryName = channel === 'release' ? 'seaow-music' : `seaow-music-${channel}`;
	const setupStem =
		channel === 'release'
			? 'SeaowMusic'
			: channel === 'beta'
				? 'SeaowMusic-Beta'
				: channel === 'nightly'
					? 'SeaowMusic-Nightly'
					: `SeaowMusic-${channel.toUpperCase()}`;
	const productName =
		channel === 'release'
			? 'Seaow Music'
			: channel === 'beta'
				? 'Seaow Music Beta'
				: channel === 'nightly'
					? 'Seaow Music Nightly'
					: `Seaow Music ${channel === 'canary' ? 'Canary' : 'PTB'}`;

	const candidateDirs = windowsDir
		? [path.resolve(windowsDir)]
		: [
				path.join(repoRoot, 'target', 'x86_64-pc-windows-msvc', 'release'),
				path.join(repoRoot, 'target', 'release')
			];

	const chosenDir = candidateDirs.find((dir) => fs.existsSync(path.join(dir, `${binaryName}.exe`)));
	if (!chosenDir) {
		if (required) {
			throw new Error(`Missing Windows binary ${binaryName}.exe in: ${candidateDirs.join(', ')}`);
		}
		return null;
	}

	const exePath = path.join(chosenDir, `${binaryName}.exe`);
	const exeSigPath = `${exePath}.sig`;
	const exeSignature = readValidatedSignature(exePath, exeSigPath);

	const setupCandidates = [
		path.join(chosenDir, `${setupStem}_${version}_x64-setup.exe`),
		path.join(chosenDir, 'bundle', 'nsis', `${productName}_${version}_x64-setup.exe`)
	];
	const setupPath = setupCandidates.find((p) => fs.existsSync(p));
	if (!setupPath) {
		throw new Error(`Missing Windows NSIS installer for ${channel} v${version} (checked ${setupCandidates.join(', ')}).`);
	}
	const setupSigPath = `${setupPath}.sig`;
	readValidatedSignature(setupPath, setupSigPath);

	return {
		exePath,
		exeSigPath,
		exeSignature,
		setupPath,
		setupSigPath
	};
}

export function resolveLinuxArtifacts({ repoRoot = REPO_ROOT, channel, linuxDir, required = false } = {}) {
	const outDir = linuxDir
		? path.resolve(linuxDir)
		: path.join(repoRoot, 'apps', 'desktop', 'assets', 'linux', 'out', channel);
	const binPath = path.join(outDir, 'seaow-music-linux-x86_64');
	if (!fs.existsSync(binPath)) {
		if (required) {
			throw new Error(`Missing Linux binary: ${binPath}`);
		}
		return null;
	}
	const binSigPath = `${binPath}.sig`;
	const binSignature = readValidatedSignature(binPath, binSigPath);

	const installers = [];
	for (const name of ['SeaowMusic_latest_x86_64.deb', 'SeaowMusic_latest_x86_64.rpm', 'SeaowMusic_latest_x86_64.AppImage']) {
		const full = path.join(outDir, name);
		if (fs.existsSync(full) && fs.statSync(full).isFile() && fs.statSync(full).size > 0) {
			installers.push({ name, path: full });
		}
	}

	return {
		binPath,
		binSigPath,
		binSignature,
		installers
	};
}

export function buildPlatformEntries({ channel, version, windows, linux }) {
	const versionPrefix = `updates/${channel}/${version}`;
	const platforms = {};
	if (windows) {
		platforms['windows-x86_64'] = {
			signature: windows.exeSignature,
			url: `${PUBLIC_ORIGIN}${versionPrefix}/seaow-music-windows-x64.exe`
		};
	}
	if (linux) {
		platforms['linux-x86_64'] = {
			signature: linux.binSignature,
			url: `${PUBLIC_ORIGIN}${versionPrefix}/seaow-music-linux-x86_64`
		};
	}
	return platforms;
}

export function mergeDesktopManifest({
	existingManifest = null,
	version,
	notes = DEFAULT_NOTES,
	pubDate = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z'),
	newPlatforms,
	replacePlatforms = false
}) {
	if (typeof version !== 'string' || !SEMVER_RE.test(version)) {
		throw new Error(`Invalid desktop release version: ${version}`);
	}
	if (!newPlatforms || typeof newPlatforms !== 'object' || Object.keys(newPlatforms).length === 0) {
		throw new Error('At least one platform entry is required to build latest.json.');
	}

	const mergedPlatforms = {};
	if (
		!replacePlatforms &&
		existingManifest &&
		existingManifest.version === version &&
		existingManifest.platforms &&
		typeof existingManifest.platforms === 'object' &&
		!Array.isArray(existingManifest.platforms)
	) {
		for (const [platformKey, entry] of Object.entries(existingManifest.platforms)) {
			if (entry && typeof entry.signature === 'string' && entry.signature.trim() && typeof entry.url === 'string' && entry.url.trim()) {
				mergedPlatforms[platformKey] = {
					signature: entry.signature.trim(),
					url: entry.url.trim()
				};
			}
		}
	}

	for (const [platformKey, entry] of Object.entries(newPlatforms)) {
		if (!entry || typeof entry.signature !== 'string' || !entry.signature.trim() || typeof entry.url !== 'string' || !entry.url.trim()) {
			throw new Error(`Invalid platform entry for ${platformKey}`);
		}
		mergedPlatforms[platformKey] = {
			signature: entry.signature.trim(),
			url: entry.url.trim()
		};
	}

	return {
		version,
		notes: String(notes ?? DEFAULT_NOTES),
		pub_date: pubDate,
		platforms: mergedPlatforms
	};
}

export async function fetchExistingDesktopManifest(channel, fetchFn = fetch) {
	if (!VALID_CHANNELS.includes(channel)) {
		throw new Error(`Invalid desktop channel: ${channel}`);
	}
	const url = `${PUBLIC_ORIGIN}updates/${channel}/latest.json?verify=${Date.now()}`;
	const res = await fetchFn(url, { headers: { 'Cache-Control': 'no-cache' } });
	if (res.status === 404) return null;
	if (!res.ok) {
		throw new Error(`Failed to fetch existing manifest (${res.status}) at ${url}`);
	}
	return await res.json();
}

export async function verifyPublicBytes(url, expectedSha256, expectedSize, fetchFn = fetch) {
	const parsed = new URL(url);
	if (
		parsed.protocol !== 'https:' ||
		!ALLOWED_PUBLIC_HOSTS.has(parsed.hostname) ||
		!parsed.pathname.startsWith('/updates/')
	) {
		throw new Error(`Unsafe desktop public verification URL: ${url}`);
	}
	const res = await fetchFn(url, { headers: { 'Cache-Control': 'no-cache' } });
	if (!res.ok) {
		throw new Error(`Public desktop verification failed (${res.status}) for ${url}`);
	}
	const bytes = Buffer.from(await res.arrayBuffer());
	if (expectedSize !== undefined && bytes.length !== expectedSize) {
		throw new Error(`Public size mismatch for ${url}: expected ${expectedSize}, got ${bytes.length}`);
	}
	const actualSha = sha256Bytes(bytes);
	if (actualSha !== expectedSha256) {
		throw new Error(`Public SHA-256 mismatch for ${url}: expected ${expectedSha256}, got ${actualSha}`);
	}
}

function putUpdateObject(channel, key, filePath) {
	assertSafeDesktopR2Key(key, channel);
	publishUpdateFileViaSsh(key, filePath);
}

async function main() {
	const args = parseArgs(process.argv.slice(2));
	const tauriConfPath = path.join(REPO_ROOT, 'apps', 'desktop', 'shell', 'tauri.conf.json');
	const version = args.version ?? JSON.parse(fs.readFileSync(tauriConfPath, 'utf8')).version;
	if (!SEMVER_RE.test(version)) {
		throw new Error(`Invalid desktop version in tauri.conf.json: ${version}`);
	}

	const windows = args.linuxOnly
		? null
		: resolveWindowsArtifacts({
				repoRoot: REPO_ROOT,
				channel: args.channel,
				version,
				windowsDir: args.windowsDir,
				required: args.windowsOnly
			});
	const linux = args.windowsOnly
		? null
		: resolveLinuxArtifacts({
				repoRoot: REPO_ROOT,
				channel: args.channel,
				linuxDir: args.linuxDir,
				required: args.linuxOnly
			});

	if (!windows && !linux) {
		throw new Error(
			`No signed Windows or Linux artifacts found for channel=${args.channel} v${version}.`
		);
	}

	const newPlatforms = buildPlatformEntries({
		channel: args.channel,
		version,
		windows,
		linux
	});

	let existingManifest = null;
	if (!args.replacePlatforms) {
		existingManifest = await fetchExistingDesktopManifest(args.channel);
	}

	const manifest = mergeDesktopManifest({
		existingManifest,
		version,
		notes: args.notes,
		newPlatforms,
		replacePlatforms: args.replacePlatforms
	});

	const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'seaow-desktop-deploy-'));
	const manifestSnapshot = path.join(tempDir, 'latest.json');
	try {
		const manifestText = JSON.stringify(manifest, null, 2) + '\n';
		fs.writeFileSync(manifestSnapshot, manifestText, 'utf8');
		console.log(
			`Generated desktop manifest for ${args.channel} v${version} (platforms: ${Object.keys(manifest.platforms).join(', ')})`
		);
		if (args.manifestOnly) {
			console.log(manifestText);
			return;
		}

		const versionPrefix = `updates/${args.channel}/${version}`;
		const immutable = 'public,max-age=31536000,immutable';
		const mutable = 'no-cache,max-age=0,must-revalidate';
		const verifiedUploads = [];

		const uploadAndTrack = (key, filePath) => {
			const bytes = fs.readFileSync(filePath);
			putUpdateObject(args.channel, key, filePath);
			verifiedUploads.push({
				url: `${PUBLIC_ORIGIN}${key}`,
				sha256: sha256Bytes(bytes),
				size: bytes.length
			});
		};

		if (windows) {
			uploadAndTrack(`${versionPrefix}/seaow-music-windows-x64.exe`, windows.exePath);
			uploadAndTrack(`${versionPrefix}/seaow-music-windows-x64.exe.sig`, windows.exeSigPath);
			uploadAndTrack(`${versionPrefix}/SeaowMusic-Setup.exe`, windows.setupPath);
			uploadAndTrack(`${versionPrefix}/SeaowMusic-Setup.exe.sig`, windows.setupSigPath);
			uploadAndTrack(`updates/${args.channel}/SeaowMusic-Setup.exe`, windows.setupPath);
			uploadAndTrack(`updates/${args.channel}/SeaowMusic-Setup.exe.sig`, windows.setupSigPath);
		}

		if (linux) {
			uploadAndTrack(`${versionPrefix}/seaow-music-linux-x86_64`, linux.binPath);
			uploadAndTrack(`${versionPrefix}/seaow-music-linux-x86_64.sig`, linux.binSigPath);
			for (const installer of linux.installers) {
				uploadAndTrack(`${versionPrefix}/${installer.name}`, installer.path);
				uploadAndTrack(`updates/${args.channel}/${installer.name}`, installer.path);
			}
		}

		for (const item of verifiedUploads) {
			await verifyPublicBytes(`${item.url}?verify=${Date.now()}`, item.sha256, item.size);
		}

		const latestKey = `updates/${args.channel}/latest.json`;
		const manifestBuf = Buffer.from(manifestText, 'utf8');
		putUpdateObject(args.channel, latestKey, manifestSnapshot);
		await verifyPublicBytes(
			`${PUBLIC_ORIGIN}${latestKey}?verify=${Date.now()}`,
			sha256Bytes(manifestBuf),
			manifestBuf.length
		);

		console.log(`Published Seaow Music Desktop (${args.channel}) v${version} -> ${PUBLIC_ORIGIN}${latestKey}`);
	} finally {
		fs.rmSync(tempDir, { recursive: true, force: true });
	}
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	main().catch((err) => {
		console.error(err?.message ?? err);
		process.exit(1);
	});
}
