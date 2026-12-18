#!/usr/bin/env node
// Cross-platform (Linux / macOS / Windows) publisher for signed Seaow Music Android OTA UI bundles.
// Publishes strictly under updates/android/ui/1/ via atomic SSH/SCP to GCP VM `seaow` (/opt/seaow/updates).

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { isValidUiAssetPath } from './build_ui_bundle.mjs';
import {
	ALLOWED_PUBLIC_HOSTS,
	publishUpdateFileViaSsh,
	resolvePublicOrigin
} from '../shared/publish_updates_ssh.mjs';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, '../..');
const UI_PREFIX = 'updates/android/ui/1/';
const PUBLIC_ORIGIN = resolvePublicOrigin();

const MIME_BY_EXT = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'application/javascript',
	'.mjs': 'application/javascript',
	'.css': 'text/css; charset=utf-8',
	'.json': 'application/json',
	'.svg': 'image/svg+xml',
	'.png': 'image/png',
	'.jpg': 'image/jpeg',
	'.jpeg': 'image/jpeg',
	'.gif': 'image/gif',
	'.webp': 'image/webp',
	'.avif': 'image/avif',
	'.ico': 'image/x-icon',
	'.woff': 'font/woff',
	'.woff2': 'font/woff2',
	'.ttf': 'font/ttf',
	'.otf': 'font/otf',
	'.txt': 'text/plain; charset=utf-8'
};

function sha256Bytes(buf) {
	return createHash('sha256').update(buf).digest('hex');
}

export function assertSafeUiR2Key(key) {
	if (!key.startsWith(UI_PREFIX)) throw new Error(`UI publication cannot write outside ${UI_PREFIX}: ${key}`);
	const rel = key.slice(UI_PREFIX.length);
	if (rel === 'latest.json') return;
	const slash = rel.indexOf('/');
	if (slash <= 0) throw new Error(`Unsafe UI R2 key: ${key}`);
	const releaseId = rel.slice(0, slash);
	const assetPath = rel.slice(slash + 1);
	if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(releaseId) || !isValidUiAssetPath(assetPath)) {
		throw new Error(`Unsafe UI R2 key: ${key}`);
	}
}

function putUpdateObject(key, filePath) {
	assertSafeUiR2Key(key);
	publishUpdateFileViaSsh(key, filePath);
}

async function verifyPublicBytes(url, expectedSha256) {
	const parsed = new URL(url);
	if (parsed.protocol !== 'https:' || !ALLOWED_PUBLIC_HOSTS.has(parsed.hostname) || !parsed.pathname.startsWith(`/${UI_PREFIX}`)) {
		throw new Error(`Unsafe UI public verification URL: ${url}`);
	}
	const res = await fetch(url, { headers: { 'Cache-Control': 'no-cache' } });
	if (!res.ok) throw new Error(`Public UI verification failed (${res.status}) for ${url}`);
	const bytes = Buffer.from(await res.arrayBuffer());
	if (sha256Bytes(bytes) !== expectedSha256) {
		throw new Error(`Public UI digest mismatch for ${url}`);
	}
}

function parseArgs(argv) {
	const map = {};
	for (let i = 0; i < argv.length; i++) {
		const key = argv[i];
		if (key.startsWith('--') && argv[i + 1]) map[key.slice(2)] = argv[++i];
	}
	return map;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const args = parseArgs(process.argv.slice(2));
	const bundleDir = path.resolve(args.bundle ?? '');
	const verifierPath = path.resolve(args.verifier ?? '');
	const nativeCode = Number(args['native-version-code']);
	const publicKeyPath = path.resolve(args['public-key'] ?? path.join(REPO_ROOT, 'apps', 'android', 'ui_update_public_key.txt'));

	if (!bundleDir || !fs.existsSync(path.join(bundleDir, 'latest.json'))) {
		throw new Error('Missing signed bundle latest.json');
	}
	if (!verifierPath || !fs.existsSync(verifierPath) || !Number.isSafeInteger(nativeCode) || nativeCode < 1_000_000) {
		throw new Error('Valid --verifier and --native-version-code (>= 1000000) are required.');
	}

	const envelopePath = path.join(bundleDir, 'latest.json');
	const verifierOut = execFileSync(verifierPath, [envelopePath, publicKeyPath, String(nativeCode)], { encoding: 'utf8' }).trim();
	const receipt = JSON.parse(verifierOut);
	if (!receipt.verified) throw new Error('Native verifier rejected UI bundle.');

	const envelope = JSON.parse(fs.readFileSync(envelopePath, 'utf8'));
	const manifest = JSON.parse(Buffer.from(envelope.manifestBase64, 'base64').toString('utf8'));
	const versionRoot = `${UI_PREFIX}${manifest.releaseId}/`;

	for (const file of manifest.files) {
		const localPath = path.join(bundleDir, 'bundle', file.path);
		if (sha256Bytes(fs.readFileSync(localPath)) !== file.sha256) {
			throw new Error(`Local asset digest mismatch: ${file.path}`);
		}
		const contentType = MIME_BY_EXT[path.extname(file.path).toLowerCase()];
		if (!contentType) throw new Error(`Unsupported MIME type for ${file.path}`);
		const key = `${versionRoot}${file.path}`;
		putUpdateObject(key, localPath);
		await verifyPublicBytes(`${PUBLIC_ORIGIN}${key}`, file.sha256);
	}

	const envelopeHash = sha256Bytes(fs.readFileSync(envelopePath));
	const versionManifestKey = `${versionRoot}release-manifest.json`;
	putUpdateObject(versionManifestKey, envelopePath);
	await verifyPublicBytes(`${PUBLIC_ORIGIN}${versionManifestKey}`, envelopeHash);

	const latestKey = `${UI_PREFIX}latest.json`;
	putUpdateObject(latestKey, envelopePath);
	await verifyPublicBytes(`${PUBLIC_ORIGIN}${latestKey}?verify=${Date.now()}`, envelopeHash);

	console.log(`Published signed Seaow Android UI release ${manifest.releaseId} -> ${PUBLIC_ORIGIN}${latestKey}`);
}
