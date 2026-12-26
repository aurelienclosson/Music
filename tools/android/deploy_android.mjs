#!/usr/bin/env node
// Cross-platform (Linux / macOS / Windows) publisher for signed Seaow Music Android APKs.
// Verifies APK signature & metadata, uploads via atomic SSH/SCP to GCP VM `seaow` (/opt/seaow/updates),
// verifies public HTTPS bytes & SHA-256 on cdn.seaow.com (or music.seaow.com), and publishes updates/android/latest.json last.

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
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
export const ANDROID_PREFIX = 'updates/android/';
export const VALID_ANDROID_CHANNELS = ['release', 'beta', 'nightly'];
const DEFAULT_NOTES = 'Mise à jour mobile et améliorations de performance.';
const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const SHA256_RE = /^[0-9a-f]{64}$/;

export function androidChannelPrefix(channel = 'release') {
	const normalized = String(channel ?? 'release').trim().toLowerCase();
	if (!VALID_ANDROID_CHANNELS.includes(normalized)) {
		throw new Error(`Invalid Android channel: ${channel} (expected release, beta or nightly).`);
	}
	return normalized === 'release' ? ANDROID_PREFIX : `${ANDROID_PREFIX}${normalized}/`;
}

export function expectedAndroidPackageName(channel = 'release') {
	const normalized = String(channel ?? 'release').trim().toLowerCase();
	if (!VALID_ANDROID_CHANNELS.includes(normalized)) {
		throw new Error(`Invalid Android channel: ${channel} (expected release, beta or nightly).`);
	}
	return normalized === 'release' ? 'com.seaow.music' : `com.seaow.music.${normalized}`;
}

export function sha256Bytes(buf) {
	return createHash('sha256').update(buf).digest('hex');
}

export function assertSafeAndroidR2Key(key, channel = 'release') {
	const prefix = androidChannelPrefix(channel);
	if (typeof key !== 'string' || !key.startsWith(prefix)) {
		throw new Error(`Mobile publication cannot write outside ${prefix}: ${key}`);
	}
	if (key.includes('\\') || key.includes('%') || key.includes('//')) {
		throw new Error(`Unsafe Android R2 key: ${key}`);
	}
	const segments = key.split('/');
	if (segments.some((seg) => !seg || seg === '.' || seg === '..' || seg.endsWith('.'))) {
		throw new Error(`Unsafe Android R2 key segment: ${key}`);
	}
	const rel = key.slice(prefix.length);
	if (rel === 'latest.json' || rel === 'SeaowMusic_latest_arm64.apk') return;
	if (!/^[A-Za-z0-9._-]+\/[A-Za-z0-9._-]+\.apk$/.test(rel)) {
		throw new Error(`Unsafe Android R2 key path: ${key}`);
	}
}

export function assertSafeApkPath(apkPath) {
	if (typeof apkPath !== 'string' || !apkPath.trim()) {
		throw new Error('APK path is required.');
	}
	const base = path.basename(apkPath).toLowerCase();
	if (!base.endsWith('.apk')) {
		throw new Error(`Expected an .apk file, got: ${apkPath}`);
	}
	if (base.endsWith('-unsigned.apk')) {
		throw new Error(`Refusing to deploy unsigned APK: ${apkPath}`);
	}
}

export function resolveAndroidApkPath({ repoRoot = REPO_ROOT, distribution = 'direct', apkPath } = {}) {
	if (distribution !== 'direct' && distribution !== 'store') {
		throw new Error(`Invalid distribution flavor: ${distribution} (expected direct or store).`);
	}
	const resolved = apkPath
		? path.resolve(apkPath)
		: path.join(repoRoot, 'apps', 'android', 'out', distribution, 'SeaowMusic_latest_arm64.apk');
	assertSafeApkPath(resolved);
	return resolved;
}

export function parseAapt2Badging(output, channel = 'release') {
	if (typeof output !== 'string' || !output.trim()) {
		throw new Error('Empty aapt2 dump badging output.');
	}
	const packageLines = output
		.split(/\r?\n/)
		.map((l) => l.trim())
		.filter((l) => l.startsWith('package: '));
	if (packageLines.length !== 1) {
		throw new Error('APK metadata does not contain a unique package line.');
	}
	const line = packageLines[0];
	const nameMatch = line.match(/\bname='([^']+)'/);
	const codeMatch = line.match(/\bversionCode='(\d+)'/);
	const verMatch = line.match(/\bversionName='([^']+)'/);
	const expectedPkg = expectedAndroidPackageName(channel);
	if (!nameMatch || nameMatch[1] !== expectedPkg || !codeMatch || !verMatch) {
		throw new Error(`APK metadata does not identify Seaow Music (${expectedPkg}) and its version.`);
	}
	const versionName = verMatch[1];
	const versionCode = Number(codeMatch[1]);
	if (!SEMVER_RE.test(versionName)) {
		throw new Error(`Invalid Android release versionName: ${versionName}`);
	}
	if (!Number.isSafeInteger(versionCode) || versionCode < 1) {
		throw new Error(`Invalid Android versionCode: ${codeMatch[1]}`);
	}
	return {
		packageName: nameMatch[1],
		versionName,
		versionCode
	};
}

export function buildAndroidManifest({
	version,
	versionCode,
	notes = DEFAULT_NOTES,
	pubDate = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z'),
	downloadUrl,
	sha256,
	size
}) {
	if (typeof version !== 'string' || !SEMVER_RE.test(version)) {
		throw new Error(`Invalid Android release version: ${version}`);
	}
	if (versionCode !== undefined && (!Number.isSafeInteger(versionCode) || versionCode < 1)) {
		throw new Error(`Invalid Android versionCode: ${versionCode}`);
	}
	const normalizedSha = String(sha256 ?? '').trim().toLowerCase();
	if (!SHA256_RE.test(normalizedSha)) {
		throw new Error(`Invalid APK SHA-256 digest: ${sha256}`);
	}
	if (!Number.isSafeInteger(size) || size <= 0) {
		throw new Error(`Invalid APK byte size: ${size}`);
	}
	const parsedUrl = new URL(downloadUrl);
	if (
		parsedUrl.protocol !== 'https:' ||
		!ALLOWED_PUBLIC_HOSTS.has(parsedUrl.hostname) ||
		!parsedUrl.pathname.startsWith(`/${ANDROID_PREFIX}`) ||
		!parsedUrl.pathname.toLowerCase().endsWith('.apk')
	) {
		throw new Error(`Unsafe Android download URL: ${downloadUrl}`);
	}
	return {
		version,
		...(versionCode !== undefined ? { versionCode } : {}),
		notes: String(notes ?? DEFAULT_NOTES),
		pub_date: pubDate,
		url: downloadUrl,
		sha256: normalizedSha,
		size,
		platforms: {
			'android-arm64': {
				url: downloadUrl,
				sha256: normalizedSha,
				size
			},
			'android-aarch64': {
				url: downloadUrl,
				sha256: normalizedSha,
				size
			}
		}
	};
}

export function parseArgs(argv) {
	const out = {
		channel: 'release',
		distribution: 'direct',
		notes: DEFAULT_NOTES,
		manifestOnly: false
	};
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i];
		if (arg === '--manifest-only') {
			out.manifestOnly = true;
		} else if (
			arg === '--channel' ||
			arg === '--distribution' ||
			arg === '--apk' ||
			arg === '--notes' ||
			arg === '--expected-version'
		) {
			if (i + 1 >= argv.length) throw new Error(`Missing value for ${arg}`);
			const val = argv[++i];
			if (arg === '--channel') out.channel = val.toLowerCase();
			else if (arg === '--distribution') out.distribution = val;
			else if (arg === '--apk') out.apk = val;
			else if (arg === '--notes') out.notes = val;
			else if (arg === '--expected-version') out.expectedVersion = val;
		} else if (arg.startsWith('--channel=')) {
			out.channel = arg.slice('--channel='.length).toLowerCase();
		} else if (arg.startsWith('--distribution=')) {
			out.distribution = arg.slice('--distribution='.length);
		} else if (arg.startsWith('--apk=')) {
			out.apk = arg.slice('--apk='.length);
		} else if (arg.startsWith('--notes=')) {
			out.notes = arg.slice('--notes='.length);
		} else if (arg.startsWith('--expected-version=')) {
			out.expectedVersion = arg.slice('--expected-version='.length);
		} else {
			throw new Error(`Unknown option: ${arg}`);
		}
	}
	if (!VALID_ANDROID_CHANNELS.includes(out.channel)) {
		throw new Error(`Invalid --channel: ${out.channel} (expected release, beta or nightly)`);
	}
	if (out.distribution !== 'direct' && out.distribution !== 'store') {
		throw new Error(`Invalid --distribution: ${out.distribution} (expected direct or store)`);
	}
	return out;
}

function compareVersionsDesc(a, b) {
	const pa = a.split('.').map((n) => Number.parseInt(n, 10) || 0);
	const pb = b.split('.').map((n) => Number.parseInt(n, 10) || 0);
	const len = Math.max(pa.length, pb.length);
	for (let i = 0; i < len; i++) {
		const diff = (pb[i] ?? 0) - (pa[i] ?? 0);
		if (diff !== 0) return diff;
	}
	return b.localeCompare(a);
}

function findSdkTool(toolName) {
	const exeName = process.platform === 'win32'
		? (toolName === 'apksigner' ? 'apksigner.bat' : `${toolName}.exe`)
		: toolName;
	const sdkCandidates = [
		process.env.ANDROID_HOME,
		process.env.ANDROID_SDK_ROOT,
		path.join(os.homedir(), '.local', 'opt', 'android-sdk'),
		path.join(os.homedir(), 'Android', 'Sdk'),
		process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, 'Android', 'Sdk') : null
	].filter(Boolean);

	for (const sdk of sdkCandidates) {
		const buildToolsDir = path.join(sdk, 'build-tools');
		if (!fs.existsSync(buildToolsDir)) continue;
		const dirs = fs.readdirSync(buildToolsDir, { withFileTypes: true })
			.filter((d) => d.isDirectory())
			.map((d) => d.name)
			.sort(compareVersionsDesc);
		for (const verDir of dirs) {
			const candidate = path.join(buildToolsDir, verDir, exeName);
			if (fs.existsSync(candidate)) return candidate;
		}
	}
	return exeName;
}

function putUpdateObject(key, filePath, channel = 'release') {
	assertSafeAndroidR2Key(key, channel);
	publishUpdateFileViaSsh(key, filePath);
}

export async function verifyPublicBytes(url, expectedSha256, expectedSize, fetchFn = fetch) {
	const parsed = new URL(url);
	if (
		parsed.protocol !== 'https:' ||
		!ALLOWED_PUBLIC_HOSTS.has(parsed.hostname) ||
		!parsed.pathname.startsWith(`/${ANDROID_PREFIX}`)
	) {
		throw new Error(`Unsafe Android public verification URL: ${url}`);
	}
	const res = await fetchFn(url, { headers: { 'Cache-Control': 'no-cache' } });
	if (!res.ok) {
		throw new Error(`Public Android verification failed (${res.status}) for ${url}`);
	}
	const finalParsed = new URL(res.url || url);
	if (finalParsed.protocol !== 'https:' || !ALLOWED_PUBLIC_HOSTS.has(finalParsed.hostname)) {
		throw new Error(`Unsafe redirect during Android public verification: ${res.url}`);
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

async function main() {
	const args = parseArgs(process.argv.slice(2));
	const apkPath = resolveAndroidApkPath({
		repoRoot: REPO_ROOT,
		distribution: args.distribution,
		apkPath: args.apk
	});
	if (!fs.existsSync(apkPath) || !fs.statSync(apkPath).isFile() || fs.statSync(apkPath).size === 0) {
		throw new Error(
			`No signed APK found at ${apkPath}. Build first with: bash tools/android/build_android.sh --distribution ${args.distribution} --apk-only --no-deploy`
		);
	}

	const aapt2 = findSdkTool('aapt2');
	const apksigner = findSdkTool('apksigner');
	const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'seaow-android-deploy-'));
	const signedSnapshot = path.join(tempDir, 'signed.apk');
	const manifestSnapshot = path.join(tempDir, 'latest.json');

	try {
		fs.copyFileSync(apkPath, signedSnapshot);

		execFileSync(apksigner, ['verify', '--verbose', '--print-certs', signedSnapshot], { stdio: 'inherit' });
		const badging = execFileSync(aapt2, ['dump', 'badging', signedSnapshot], { encoding: 'utf8' });
		const { versionName: version, versionCode } = parseAapt2Badging(badging, args.channel);

		if (args.expectedVersion && version !== args.expectedVersion) {
			throw new Error(`Signed APK version ${version} differs from expected version ${args.expectedVersion}.`);
		}

		const channelPrefix = androidChannelPrefix(args.channel);
		const apkBytes = fs.readFileSync(signedSnapshot);
		const apkSize = apkBytes.length;
		const apkSha256 = sha256Bytes(apkBytes);
		const shortSha = apkSha256.slice(0, 12);
		const apkKey = `${channelPrefix}${version}/SeaowMusic_arm64-${shortSha}.apk`;
		const downloadUrl = `${PUBLIC_ORIGIN}${apkKey}`;

		const manifest = buildAndroidManifest({
			version,
			versionCode,
			notes: args.notes,
			downloadUrl,
			sha256: apkSha256,
			size: apkSize
		});

		const manifestText = JSON.stringify(manifest, null, 2) + '\n';
		fs.writeFileSync(manifestSnapshot, manifestText, 'utf8');
		const outManifestDir = path.join(REPO_ROOT, 'apps', 'android', 'out', args.distribution);
		fs.mkdirSync(outManifestDir, { recursive: true });
		const localManifestPath = path.join(outManifestDir, 'latest.json');
		fs.copyFileSync(manifestSnapshot, localManifestPath);

		console.log(`Android OTA manifest generated: ${localManifestPath} (channel=${args.channel}, v${version}/${versionCode}, sha256=${shortSha}...)`);
		if (args.manifestOnly) return;

		putUpdateObject(apkKey, signedSnapshot, args.channel);
		await verifyPublicBytes(downloadUrl, apkSha256, apkSize);
		console.log(`Verified public APK bytes & SHA-256 at ${downloadUrl}`);

		const latestApkKey = `${channelPrefix}SeaowMusic_latest_arm64.apk`;
		const latestApkUrl = `${PUBLIC_ORIGIN}${latestApkKey}`;
		putUpdateObject(latestApkKey, signedSnapshot, args.channel);
		await verifyPublicBytes(`${latestApkUrl}?verify=${Date.now()}`, apkSha256, apkSize);
		console.log(`Verified public latest APK alias at ${latestApkUrl}`);

		const latestKey = `${channelPrefix}latest.json`;
		const manifestBuf = Buffer.from(manifestText, 'utf8');
		const manifestSha256 = sha256Bytes(manifestBuf);
		putUpdateObject(latestKey, manifestSnapshot, args.channel);
		await verifyPublicBytes(`${PUBLIC_ORIGIN}${latestKey}?verify=${Date.now()}`, manifestSha256, manifestBuf.length);

		console.log(`Published Seaow Music Android (${args.channel}) v${version} (${versionCode}) -> ${PUBLIC_ORIGIN}${latestKey}`);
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
