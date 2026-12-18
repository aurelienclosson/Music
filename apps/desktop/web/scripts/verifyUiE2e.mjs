#!/usr/bin/env node
/**
 * Seaow Music — Headless Chrome CDP Multi-Viewport, Multi-Theme, Multi-Language E2E Verification.
 *
 * Thin CLI orchestrator that starts the static SPA server and headless Chrome CDP session,
 * executes the matrix, desktop, and mobile verification suites in `scripts/e2e/`, and tears down
 * temporary artifacts cleanly.
 */

import { mkdtemp, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { runDesktopFlowCases, runMatrixCases } from './e2e/desktopCases.mjs';
import { BUILD_DIR, launchChrome, startStaticServer } from './e2e/harness.mjs';
import { runMobileFlowCases } from './e2e/mobileCases.mjs';
import { buildMockScript } from './e2e/mockBootstrap.mjs';

async function runSuite(cdp, baseUrl) {
	const failures = [];
	const record = async (name, fn) => {
		try {
			await fn();
			console.log(`  PASS  ${name}`);
		} catch (err) {
			const message = err instanceof Error ? err.message : String(err);
			failures.push({ name, message });
			console.error(`  FAIL  ${name}\n        ${message}`);
		}
	};

	let prevScriptId = null;
	async function setSessionScript(config) {
		if (prevScriptId) {
			await cdp.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: prevScriptId }).catch(() => {});
		}
		const { identifier } = await cdp.send('Page.addScriptToEvaluateOnNewDocument', {
			source: buildMockScript(config)
		});
		prevScriptId = identifier;
	}

	const ctx = { cdp, baseUrl, record, setSessionScript };
	await runMatrixCases(ctx);
	await runDesktopFlowCases(ctx);
	await runMobileFlowCases(ctx);

	return failures;
}

async function main() {
	const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'seaow-e2e-chrome-'));
	const { baseUrl, close: closeServer } = await startStaticServer(BUILD_DIR);
	let chrome = null;
	try {
		chrome = await launchChrome(tmpDir);
		console.log(`Seaow UI E2E CDP suite running against ${baseUrl} (${BUILD_DIR})`);
		const failures = await runSuite(chrome.cdp, baseUrl);
		console.log(`\nCompleted E2E suite: ${failures.length} failure(s).`);
		if (failures.length > 0) {
			process.exitCode = 1;
		}
	} finally {
		if (chrome) {
			await chrome.cdp.close().catch(() => {});
			try { chrome.proc.kill('SIGKILL'); } catch {}
		}
		await closeServer().catch(() => {});
		await rm(tmpDir, { recursive: true, force: true }).catch(() => {});
	}
}

await main();
