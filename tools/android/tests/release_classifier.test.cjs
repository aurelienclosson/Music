const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { pathToFileURL } = require('node:url');

const classifierUrl = pathToFileURL(path.resolve(__dirname, '../classify_android_release.mjs')).href;
const builderUrl = pathToFileURL(path.resolve(__dirname, '../build_ui_bundle.mjs')).href;
const deployerUrl = pathToFileURL(path.resolve(__dirname, '../deploy_ui_bundle.mjs')).href;

test('classify_android_release routes UI-only changes to signed OTA UI bundle (zero Auto Blocker friction)', async () => {
	const { classifyAndroidRelease } = await import(classifierUrl);
	const res = classifyAndroidRelease([
		'apps/desktop/web/src/lib/components/mobile/layout/MobileNav.svelte',
		'apps/desktop/web/src/lib/i18n/fr.ts',
		'CONTRIBUTING.md'
	]);
	assert.equal(res.kind, 'ui-only');
	assert.equal(res.channel, 'ota-ui');
	assert.equal(res.nativeFiles.length, 0);
	assert.equal(res.uiFiles.length, 2);
});

test('classify_android_release requires native store release when Android Rust/Kotlin/manifest changes', async () => {
	const { classifyAndroidRelease } = await import(classifierUrl);
	for (const nativeFile of [
		'apps/desktop/shell/src/mobile/stream_proxy.rs',
		'core/src/offline/seao.rs',
		'apps/desktop/shell/tauri.android.conf.json',
		'apps/android/app/src/main/kotlin/com/seaow/music/MainActivity.kt',
		'apps/android/app/src/main/AndroidManifest.xml'
	]) {
		const res = classifyAndroidRelease(['apps/desktop/web/src/app.css', nativeFile]);
		assert.equal(res.kind, 'native-required', `expected native-required for ${nativeFile}`);
		assert.equal(res.channel, 'store-native');
	}
});

test('classify_android_release ignores desktop-only Rust files and Android JVM test files', async () => {
	const { classifyAndroidRelease } = await import(classifierUrl);
	const res = classifyAndroidRelease([
		'apps/desktop/shell/src/desktop/tray.rs',
		'apps/desktop/shell/tauri.windows.conf.json',
		'apps/android/tests/AndroidDistributionPolicyTest.kt',
		'docs/desktop.md'
	]);
	assert.equal(res.kind, 'none');
	assert.equal(res.channel, 'none');
});

test('build_ui_bundle.mjs captures strict-CSP static build with com.seaow.music V1 metadata and rejects inline scripts', async () => {
	const { packageStaticUiBuild } = await import(builderUrl);
	const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'seaow-ui-bundle-test-'));
	try {
		const buildDir = path.join(tmp, 'static-ok');
		fs.mkdirSync(buildDir, { recursive: true });
		fs.writeFileSync(path.join(buildDir, 'index.html'), '<!doctype html><html><head><script src="/kitBoot.js"></script></head><body></body></html>');
		fs.writeFileSync(path.join(buildDir, 'kitBoot.js'), 'console.log("ok");\n');

		const outDir = path.join(tmp, 'out-ok');
		const receipt = packageStaticUiBuild({
			buildDir,
			outputDir: outDir,
			releaseId: 'v1-0-0-ui-1',
			sequence: 1,
			uiVersion: '1.0.0',
			minNativeVersionCode: 1_000_000,
			maxNativeVersionCode: 1_999_999,
			noSign: true
		});
		assert.equal(receipt.releaseId, 'v1-0-0-ui-1');
		assert.equal(receipt.fileCount, 2);
		assert.equal(receipt.signed, false);

		const manifest = JSON.parse(fs.readFileSync(path.join(outDir, 'manifest.json'), 'utf8'));
		assert.equal(manifest.package, 'com.seaow.music');
		assert.deepEqual(manifest.requiredCapabilities, ['seaow-ui-v1']);
		assert.equal(manifest.minNativeVersionCode, 1_000_000);

		// Reject inline script in index.html
		const badDir = path.join(tmp, 'static-bad');
		fs.mkdirSync(badDir, { recursive: true });
		fs.writeFileSync(path.join(badDir, 'index.html'), '<!doctype html><html><body><script>alert(1)</script></body></html>');
		assert.throws(() => packageStaticUiBuild({
			buildDir: badDir,
			outputDir: path.join(tmp, 'out-bad'),
			releaseId: 'v1-0-0-ui-2',
			sequence: 2,
			uiVersion: '1.0.0',
			minNativeVersionCode: 1_000_000,
			maxNativeVersionCode: 1_999_999,
			noSign: true
		}), /Strict CSP violation/);
	} finally {
		fs.rmSync(tmp, { recursive: true, force: true });
	}
});

test('deploy_ui_bundle.mjs restricts R2 keys strictly to updates/android/ui/1/', async () => {
	const { assertSafeUiR2Key } = await import(deployerUrl);
	assert.doesNotThrow(() => assertSafeUiR2Key('updates/android/ui/1/latest.json'));
	assert.doesNotThrow(() => assertSafeUiR2Key('updates/android/ui/1/v1-0-0-ui-1/index.html'));
	assert.throws(() => assertSafeUiR2Key('updates/android/latest.json'));
	assert.throws(() => assertSafeUiR2Key('updates/release/latest.json'));
	assert.throws(() => assertSafeUiR2Key('updates/android/ui/1/../escape.json'));
});
