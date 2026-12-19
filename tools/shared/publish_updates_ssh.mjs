/**
 * Shared atomic SSH/SCP publisher for Seaow Music updates (configured via
 * `SEAOW_DEPLOY_USER` and `SEAOW_DEPLOY_HOST`), defaulting `SEAOW_PUBLIC_ORIGIN`
 * to `https://music.seaow.com/` while allowlisting both `cdn.seaow.com` and `music.seaow.com`.
 */

import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import path from 'node:path';

export const DEFAULT_DEPLOY_USER = (process.env.SEAOW_DEPLOY_USER || '').trim();
export const DEFAULT_DEPLOY_HOST = (process.env.SEAOW_DEPLOY_HOST || '').trim();
export const DEFAULT_DEPLOY_DIR = (process.env.SEAOW_DEPLOY_DIR || '/opt/seaow/updates').replace(/\/+$/, '');
export const ALLOWED_PUBLIC_HOSTS = new Set(['cdn.seaow.com', 'music.seaow.com']);

export function resolvePublicOrigin() {
	const raw = (process.env.SEAOW_PUBLIC_ORIGIN || 'https://music.seaow.com/').trim();
	const parsed = new URL(raw);
	if (parsed.protocol !== 'https:' || !ALLOWED_PUBLIC_HOSTS.has(parsed.hostname)) {
		throw new Error(`Unsafe SEAOW_PUBLIC_ORIGIN: ${raw}`);
	}
	return `${parsed.origin}/`;
}

export function remoteTargetPathForKey(key, remoteRoot = DEFAULT_DEPLOY_DIR) {
	if (typeof key !== 'string' || !key.startsWith('updates/')) {
		throw new Error(`Update key must start with updates/: ${key}`);
	}
	if (key.includes('\\') || key.includes('%') || key.includes('//') || key.includes('\0')) {
		throw new Error(`Unsafe update key: ${key}`);
	}
	const rel = key.slice('updates/'.length);
	const segments = rel.split('/');
	if (
		!rel ||
		segments.some((s) => !s || s === '.' || s === '..' || s.endsWith('.') || !/^[A-Za-z0-9._-]+$/.test(s))
	) {
		throw new Error(`Unsafe update key segment: ${key}`);
	}
	return `${remoteRoot.replace(/\/+$/, '')}/${rel}`;
}

export function publishUpdateFileViaSsh(key, localFilePath, options = {}) {
	const user = (options.user || process.env.SEAOW_DEPLOY_USER || DEFAULT_DEPLOY_USER).trim();
	const host = (options.host || process.env.SEAOW_DEPLOY_HOST || DEFAULT_DEPLOY_HOST).trim();
	if (!user || !host) {
		throw new Error('SEAOW_DEPLOY_USER and SEAOW_DEPLOY_HOST must be set before publishing updates via SSH.');
	}
	const remoteRoot = options.remoteRoot || process.env.SEAOW_DEPLOY_DIR || DEFAULT_DEPLOY_DIR;
	const execFn = options.execFileSync || execFileSync;

	const remotePath = remoteTargetPathForKey(key, remoteRoot);
	const remoteDir = path.posix.dirname(remotePath);
	const suffix = `${process.pid}.${crypto.randomBytes(4).toString('hex')}`;
	const remoteTmp = `${remotePath}.part.${suffix}`;
	const target = `${user}@${host}`;

	// 1. Ensure parent directory exists on seaow with group-writable setgid permissions
	execFn(
		'ssh',
		['-o', 'BatchMode=yes', '-o', 'ConnectTimeout=15', target, `mkdir -p '${remoteDir}'`],
		{ stdio: 'inherit' }
	);

	// 2. Upload to temporary staging filename first so readers never see partial bytes
	execFn(
		'scp',
		['-q', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=15', localFilePath, `${target}:${remoteTmp}`],
		{ stdio: 'inherit' }
	);

	// 3. Set readable permissions and atomically replace destination
	execFn(
		'ssh',
		[
			'-o',
			'BatchMode=yes',
			'-o',
			'ConnectTimeout=15',
			target,
			`chmod 0664 '${remoteTmp}' && mv -f '${remoteTmp}' '${remotePath}'`
		],
		{ stdio: 'inherit' }
	);

	return remotePath;
}
