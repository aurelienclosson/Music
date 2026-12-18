const test = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '../../..');

function pickExecTempRoot() {
  const candidates = [os.tmpdir(), path.join(repoRoot, 'target')];
  for (const base of candidates) {
    try {
      fs.mkdirSync(base, { recursive: true });
      const probeDir = fs.mkdtempSync(path.join(base, 'seaow-exec-probe-'));
      try {
        const probeScript = path.join(probeDir, 'probe.sh');
        fs.writeFileSync(probeScript, '#!/usr/bin/env bash\nexit 0\n', { mode: 0o755 });
        const res = spawnSync(probeScript, [], { stdio: 'ignore' });
        if (res.status === 0) return base;
      } finally {
        fs.rmSync(probeDir, { recursive: true, force: true });
      }
    } catch {
      // try next candidate
    }
  }
  return os.tmpdir();
}

test('Android packaging safeguards (PowerShell parser and isolated fixtures)', { skip: process.platform !== 'win32' }, () => {
  const result = spawnSync('powershell.exe', [
    '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
    '-File', path.join(__dirname, 'build.test.ps1'),
  ], { encoding: 'utf8' });
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
  process.stdout.write(result.stdout);
});

test('PowerShell build and deploy scripts align on direct distribution and out/<Distribution>', () => {
  const buildPs1 = fs.readFileSync(path.join(repoRoot, 'tools/android/build_android.ps1'), 'utf8');
  assert.match(buildPs1, /\[string\]\$Distribution\s*=\s*'direct'/);
  assert.match(buildPs1, /Join-Path\s+'apps\\android\\out'\s+\$Distribution/);
  assert.match(buildPs1, /& \$deployScript -Distribution \$Distribution .* -ApkPath \$finalApk/);
  const deployPs1 = fs.readFileSync(path.join(repoRoot, 'tools/android/deploy_android.ps1'), 'utf8');
  assert.match(deployPs1, /\[string\]\$Distribution\s*=\s*'direct'/);
  assert.match(deployPs1, /Join-Path\s+'apps\\android\\out'\s+\$Distribution/);
  const deployPs1Test = fs.readFileSync(path.join(repoRoot, 'tools/android/tests/deploy.test.ps1'), 'utf8');
  assert.match(deployPs1Test, /\/opt\/seaow\/updates/);
  assert.match(deployPs1Test, /apps\\android\\out\\direct/);
});

test('build_android.sh fails closed when unsigned and never overwrites SeaowMusic_latest_arm64.apk', { skip: process.platform === 'win32' }, () => {
  const execBase = pickExecTempRoot();
  const root = fs.mkdtempSync(path.join(execBase, 'seaow-build-sh-'));
  try {
    const write = (rel, content, mode = 0o644) => {
      const full = path.join(root, rel);
      fs.mkdirSync(path.dirname(full), { recursive: true });
      fs.writeFileSync(full, content, { mode });
    };

    write('tools/android/build_android.sh', fs.readFileSync(path.join(repoRoot, 'tools/android/build_android.sh'), 'utf8'), 0o755);
    write('apps/desktop/shell/tauri.android.conf.json', JSON.stringify({ version: '1.0.3', bundle: { android: { versionCode: 1000003 } } }));
    write('apps/desktop/shell/gen/android/app/src/main/.keep', '');
    write('apps/desktop/web/node_modules/.bin/tauri', `#!/usr/bin/env bash
set -euo pipefail
if [[ "$(pwd -P)" != "$(cd "${root}/apps/desktop/shell" && pwd -P)" ]]; then
  echo "Expected tauri cwd to be apps/desktop/shell, got $(pwd -P)" >&2
  exit 1
fi
mkdir -p "${root}/apps/desktop/shell/gen/android/app/build/outputs/apk/arm64/release"
printf "unsigned-apk-bytes" > "${root}/apps/desktop/shell/gen/android/app/build/outputs/apk/arm64/release/app-arm64-release-unsigned.apk"
`, 0o755);

    const outDir = path.join(root, 'apps/android/out/direct');
    fs.mkdirSync(outDir, { recursive: true });
    const latestApk = path.join(outDir, 'SeaowMusic_latest_arm64.apk');
    fs.writeFileSync(latestApk, 'previous-signed-apk');

    const fakeHome = path.join(root, 'home');
    fs.mkdirSync(fakeHome, { recursive: true });

    const cleanEnv = {
      ...process.env,
      HOME: fakeHome,
      SEAOW_ANDROID_KEYSTORE_PATH: '',
      SEAOW_ANDROID_KEYSTORE_PASS: '',
      SEAOW_ANDROID_KEY_PASS: '',
      ANDROID_HOME: path.join(root, 'empty-sdk'),
      ANDROID_SDK_ROOT: path.join(root, 'empty-sdk'),
    };

    // 1. Default without signing vars: must fail closed and preserve SeaowMusic_latest_arm64.apk
    const failRes = spawnSync('bash', [path.join(root, 'tools/android/build_android.sh'), '--distribution', 'direct', '--apk-only', '--no-deploy'], {
      cwd: root,
      env: cleanEnv,
      encoding: 'utf8',
    });
    assert.notEqual(failRes.status, 0, 'build_android.sh must fail closed when signing credentials are absent');
    assert.match(failRes.stderr, /signing credentials\/keystore missing|--allow-unsigned/i);
    assert.equal(fs.readFileSync(latestApk, 'utf8'), 'previous-signed-apk');
    assert.equal(fs.readFileSync(path.join(outDir, 'SeaowMusic_1.0.3_arm64-unsigned.apk'), 'utf8'), 'unsigned-apk-bytes');

    // 2. Explicit --allow-unsigned: succeeds, keeps -unsigned.apk distinct, and does NOT touch SeaowMusic_latest_arm64.apk
    const allowRes = spawnSync('bash', [path.join(root, 'tools/android/build_android.sh'), '--distribution', 'direct', '--apk-only', '--no-deploy', '--allow-unsigned'], {
      cwd: root,
      env: cleanEnv,
      encoding: 'utf8',
    });
    assert.equal(allowRes.status, 0, allowRes.stderr + '\n' + allowRes.stdout);
    assert.equal(fs.readFileSync(latestApk, 'utf8'), 'previous-signed-apk');
    assert.equal(fs.readFileSync(path.join(outDir, 'SeaowMusic_1.0.3_arm64-unsigned.apk'), 'utf8'), 'unsigned-apk-bytes');

    // 3. Auto-sourcing android-keystore.env + apksigner verify failure preserves SeaowMusic_latest_arm64.apk
    const keystoreFile = path.join(fakeHome, 'test.jks');
    fs.writeFileSync(keystoreFile, 'dummy-jks');
    const signingEnvPath = path.join(fakeHome, '.seaow/Seaow Music/signing/android-keystore.env');
    fs.mkdirSync(path.dirname(signingEnvPath), { recursive: true });
    fs.writeFileSync(signingEnvPath, `SEAOW_ANDROID_KEYSTORE_PATH="${keystoreFile}"\nSEAOW_ANDROID_KEYSTORE_PASS="fixture-store-secret"\nSEAOW_ANDROID_KEY_PASS="fixture-key-secret"\n`);

    const buildTools = path.join(root, 'sdk/build-tools/36.0.0');
    write('sdk/build-tools/36.0.0/zipalign', `#!/usr/bin/env bash
cp -f "\${@: -2:1}" "\${@: -1:1}"
`, 0o755);
    write('sdk/build-tools/36.0.0/apksigner', `#!/usr/bin/env bash
set -euo pipefail
if [[ "\$1" == "verify" ]]; then
  if [[ "\${FAKE_VERIFY_FAIL:-0}" == "1" ]]; then exit 1; fi
  exit 0
fi
out=""
while [[ \$# -gt 0 ]]; do
  if [[ "\$1" == "--out" ]]; then out="\$2"; shift 2; else shift; fi
done
printf "verified-signed-apk" > "\$out"
`, 0o755);

    const signedEnv = {
      ...cleanEnv,
      ANDROID_HOME: path.join(root, 'sdk'),
      ANDROID_SDK_ROOT: path.join(root, 'sdk'),
    };
    const verifyFailRes = spawnSync('bash', [path.join(root, 'tools/android/build_android.sh'), '--distribution', 'direct', '--apk-only', '--no-deploy'], {
      cwd: root,
      env: { ...signedEnv, FAKE_VERIFY_FAIL: '1' },
      encoding: 'utf8',
    });
    assert.notEqual(verifyFailRes.status, 0);
    assert.equal(fs.readFileSync(latestApk, 'utf8'), 'previous-signed-apk');

    // 4. Auto-sourcing succeeds + apksigner verify succeeds -> writes SeaowMusic_latest_arm64.apk without echoing secrets
    const signedRes = spawnSync('bash', [path.join(root, 'tools/android/build_android.sh'), '--distribution', 'direct', '--apk-only', '--no-deploy'], {
      cwd: root,
      env: signedEnv,
      encoding: 'utf8',
    });
    assert.equal(signedRes.status, 0, signedRes.stderr + '\n' + signedRes.stdout);
    assert.equal(fs.readFileSync(latestApk, 'utf8'), 'verified-signed-apk');
    assert.equal(fs.readFileSync(path.join(outDir, 'SeaowMusic_1.0.3_arm64.apk'), 'utf8'), 'verified-signed-apk');
    assert.doesNotMatch(signedRes.stdout + signedRes.stderr, /fixture-store-secret|fixture-key-secret/);
    assert.ok(fs.existsSync(buildTools));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('build_linux.sh accepts --channel and --no-bump flags and succeeds when BUNDLES=deb', { skip: process.platform !== 'linux' }, () => {
  const execBase = pickExecTempRoot();
  const root = fs.mkdtempSync(path.join(execBase, 'seaow-linux-sh-'));
  try {
    const write = (rel, content, mode = 0o644) => {
      const full = path.join(root, rel);
      fs.mkdirSync(path.dirname(full), { recursive: true });
      fs.writeFileSync(full, content, { mode });
    };
    for (const file of [
      'tools/desktop/build_linux.sh',
      'apps/desktop/shell/tauri.conf.json',
      'apps/desktop/shell/tauri.linux.conf.json',
      'apps/desktop/shell/tauri.ptb.conf.json',
      'apps/desktop/shell/tauri.canary.conf.json'
    ]) {
      write(file, fs.readFileSync(path.join(repoRoot, file), 'utf8'), file.endsWith('.sh') ? 0o755 : 0o644);
    }
    const confBefore = fs.readFileSync(path.join(root, 'apps/desktop/shell/tauri.conf.json'), 'utf8');
    write('apps/desktop/shell/playback/yt-dlp', 'yt', 0o755);
    write('apps/desktop/shell/playback/deno', 'deno', 0o755);
    write('stubs/uname', '#!/usr/bin/env bash\n[[ "$1" == -s ]] && echo Linux || echo x86_64\n', 0o755);
    write('stubs/pnpm', '#!/usr/bin/env bash\nexit 0\n', 0o755);
    const keyPath = path.join(root, 'signing.key');
    fs.writeFileSync(keyPath, 'dummy-key');

    write('apps/desktop/web/node_modules/.bin/tauri', `#!/usr/bin/env bash
set -euo pipefail
if [[ "\$1" == "signer" && "\$2" == "sign" ]]; then
  target="\${@: -1}"
  printf "minisig-fixture" > "\${target}.sig"
  exit 0
fi
if [[ "\$1" == "build" ]]; then
  if [[ "$(pwd -P)" != "$(cd "${root}/apps/desktop/shell" && pwd -P)" ]]; then
    echo "Expected tauri build cwd to be apps/desktop/shell, got $(pwd -P)" >&2
    exit 1
  fi
  mkdir -p "${root}/target/release/bundle/deb"
  deb="${root}/target/release/bundle/deb/seaow-music_1.0.2_amd64.deb"
  printf "deb-fixture" > "\$deb"
  touch -d "+2 seconds" "\$deb"
  printf "bin-fixture" > "${root}/target/release/seaow-music"
  exit 0
fi
exit 1
`, 0o755);

    for (const argv of [['--channel', 'release', '--no-bump'], ['release', '--no-bump']]) {
      const res = spawnSync('bash', [path.join(root, 'tools/desktop/build_linux.sh'), ...argv], {
        cwd: root,
        env: {
          ...process.env,
          PATH: `${path.join(root, 'stubs')}:${process.env.PATH}`,
          TMPDIR: execBase,
          BUNDLES: 'deb',
          INSTALL_DEPS: '0',
          TAURI_SIGNING_PRIVATE_KEY_PATH: keyPath,
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: 'fixture-password',
        },
        encoding: 'utf8',
      });
      assert.equal(res.status, 0, res.stderr + '\n' + res.stdout);
      const outDir = path.join(root, 'apps/desktop/assets/linux/out/release');
      assert.equal(fs.readFileSync(path.join(outDir, 'SeaowMusic_latest_x86_64.deb'), 'utf8'), 'deb-fixture');
      assert.equal(fs.readFileSync(path.join(outDir, 'seaow-music-linux-x86_64'), 'utf8'), 'bin-fixture');
      assert.equal(fs.readFileSync(path.join(outDir, 'seaow-music-linux-x86_64.sig'), 'utf8'), 'minisig-fixture');
      assert.equal(fs.readFileSync(path.join(root, 'apps/desktop/shell/tauri.conf.json'), 'utf8'), confBefore);
    }
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
