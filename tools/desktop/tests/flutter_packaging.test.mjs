/**
 * Hermetic automated test suite for the Seaow Music v2.4.0 Unified Flutter
 * Desktop packaging pipeline (`tools/desktop/build_flutter_linux.sh`,
 * `tools/desktop/build_flutter_windows_nsis.sh`, and
 * `tools/desktop/flutter_installer.nsi`).
 *
 * Enforces:
 * - Deterministic root-owned Linux `.deb` packaging into `/usr/lib/<pkg>/`
 *   with `/usr/bin/<bin>` symlink, `Depends: libmpv2 | libmpv1, libgtk-3-0, libc6`,
 *   desktop entry, icons, and zero forbidden legacy artifacts.
 * - Self-extracting POSIX `seaow-music-linux-x86_64` launcher extracting
 *   atomically into `${XDG_DATA_HOME}/Seaow/<channel>/bundle/<ver>/` with
 *   `0700` directory permissions, `exec`ing `seaow-music`, and pruning older
 *   bundles when `SEAOW_UPDATE_RESTART` is set.
 * - Flutter Windows NSIS script invariants: full bundle (`seaow-music.exe`,
 *   `flutter_windows.dll`, `seaowcore.dll`, `libmpv-2.dll`, `libmpv-source.txt`,
 *   recursive `data/`, `icons/icon.ico`), `SEAOW_UPDATE_RESTART` silent mode
 *   before `MUI_LANGDLL_DISPLAY`, auto-relaunch, self-PID-safe `taskkill`,
 *   `makensis` compilation, and strict refusal of forbidden legacy artifacts.
 */
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

const repository = fileURLToPath(new URL('../../../', import.meta.url));
const bash =
  process.env.TEST_BASH ??
  (process.platform === 'win32' ? 'C:/Program Files/Git/bin/bash.exe' : 'bash');

const linuxScript = path.join(repository, 'tools/desktop/build_flutter_linux.sh');
const winScript = path.join(repository, 'tools/desktop/build_flutter_windows_nsis.sh');
const nsiPath = path.join(repository, 'tools/desktop/flutter_installer.nsi');

const sha256Hex = (buffer) => createHash('sha256').update(buffer).digest('hex');

async function createFakeLinuxBundle(baseDir) {
  const bundleDir = path.join(baseDir, 'linux_bundle');
  await fs.mkdir(path.join(bundleDir, 'lib'), { recursive: true });
  await fs.mkdir(path.join(bundleDir, 'data', 'flutter_assets'), { recursive: true });
  const runnerScript = [
    '#!/bin/sh',
    'set -eu',
    'printf "RAN:%s|ARG:%s|OTA:%s\\n" "$0" "${1:-}" "${SEAOW_UPDATE_RESTART:-}"',
    'test -f "$(dirname "$0")/lib/libseaowcore.so"',
    'test -f "$(dirname "$0")/data/icudtl.dat"',
  ].join('\n') + '\n';
  await fs.writeFile(path.join(bundleDir, 'seaow-music'), runnerScript, { mode: 0o755 });
  await fs.writeFile(path.join(bundleDir, 'lib', 'libflutter_linux_gtk.so'), 'FAKE_GTK_SO\n');
  await fs.writeFile(path.join(bundleDir, 'lib', 'libapp.so'), 'FAKE_APP_SO\n');
  await fs.writeFile(path.join(bundleDir, 'lib', 'libseaowcore.so'), 'FAKE_CORE_SO\n');
  await fs.writeFile(path.join(bundleDir, 'data', 'icudtl.dat'), 'FAKE_ICU\n');
  await fs.writeFile(path.join(bundleDir, 'data', 'flutter_assets', 'AssetManifest.json'), '{}\n');
  return bundleDir;
}

async function createFakeWindowsBundle(baseDir) {
  const bundleDir = path.join(baseDir, 'win_bundle');
  await fs.mkdir(path.join(bundleDir, 'data', 'flutter_assets', 'fonts'), { recursive: true });
  await fs.writeFile(path.join(bundleDir, 'seaow-music.exe'), 'MZ_FAKE_FLUTTER_EXE');
  await fs.writeFile(path.join(bundleDir, 'flutter_windows.dll'), 'MZ_FAKE_FLUTTER_DLL');
  await fs.writeFile(path.join(bundleDir, 'seaowcore.dll'), 'MZ_FAKE_CORE_DLL');
  await fs.writeFile(path.join(bundleDir, 'libmpv-2.dll'), 'MZ_FAKE_MPV_DLL');
  await fs.writeFile(path.join(bundleDir, 'libmpv-source.txt'), 'libmpv LGPL source notice\n');
  await fs.writeFile(path.join(bundleDir, 'extra_runtime.dll'), 'MZ_FAKE_EXTRA_DLL');
  await fs.writeFile(path.join(bundleDir, 'data', 'app.so'), 'FAKE_AOT_APP_SO');
  await fs.writeFile(path.join(bundleDir, 'data', 'icudtl.dat'), 'FAKE_ICUDTL');
  await fs.writeFile(path.join(bundleDir, 'data', 'flutter_assets', 'NOTICES'), 'licenses\n');
  await fs.writeFile(path.join(bundleDir, 'data', 'flutter_assets', 'fonts', 'test.ttf'), 'FONT');
  return bundleDir;
}

test('build_flutter_linux.sh builds root-owned .deb and working 0700 self-extracting launcher', async () => {
  if (process.platform !== 'linux') return;
  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_flutter_linux_pkg_'));
  try {
    const bundleDir = await createFakeLinuxBundle(work);
    const outDir = path.join(work, 'out');

    const buildRes = spawnSync(
      bash,
      [
        linuxScript,
        '--channel',
        'release',
        '--version',
        '2.4.0',
        '--bundle',
        bundleDir,
        '--out',
        outDir,
      ],
      { encoding: 'utf8', timeout: 30_000 }
    );
    assert.equal(buildRes.status, 0, `${buildRes.stderr}\n${buildRes.stdout}`);

    const debPath = path.join(outDir, 'SeaowMusic_latest_x86_64.deb');
    const launcherPath = path.join(outDir, 'seaow-music-linux-x86_64');
    const sumsPath = path.join(outDir, 'SHA256SUMS');

    const [debBytes, launcherBytes, sumsText] = await Promise.all([
      fs.readFile(debPath),
      fs.readFile(launcherPath),
      fs.readFile(sumsPath, 'utf8'),
    ]);
    assert.ok(debBytes.length > 0);
    assert.ok(launcherBytes.length > 0);
    assert.match(sumsText, new RegExp(`${sha256Hex(debBytes)}\\s+SeaowMusic_latest_x86_64\\.deb`));
    assert.match(sumsText, new RegExp(`${sha256Hex(launcherBytes)}\\s+seaow-music-linux-x86_64`));

    // Verify .deb metadata, Depends, root ownership, /usr/lib layout, and /usr/bin symlink.
    const infoRes = spawnSync('dpkg-deb', ['--info', debPath], { encoding: 'utf8' });
    assert.equal(infoRes.status, 0, infoRes.stderr);
    assert.match(infoRes.stdout, /Package:\s*seaow-music\b/);
    assert.match(infoRes.stdout, /Version:\s*2\.4\.0\b/);
    assert.match(infoRes.stdout, /Depends:\s*libmpv2\s*\|\s*libmpv1,\s*libgtk-3-0,\s*libc6\b/);
    assert.doesNotMatch(infoRes.stdout, /webkit|webview|deno|yt-dlp/i);

    const listRes = spawnSync('dpkg-deb', ['--contents', debPath], { encoding: 'utf8' });
    assert.equal(listRes.status, 0, listRes.stderr);
    assert.match(listRes.stdout, /root\/root/);
    assert.match(listRes.stdout, /\.\/usr\/bin\/seaow-music\s*->\s*\/usr\/lib\/seaow-music\/seaow-music/);
    assert.match(listRes.stdout, /\.\/usr\/lib\/seaow-music\/lib\/libflutter_linux_gtk\.so/);
    assert.match(listRes.stdout, /\.\/usr\/lib\/seaow-music\/lib\/libseaowcore\.so/);
    assert.match(listRes.stdout, /\.\/usr\/lib\/seaow-music\/data\/icudtl\.dat/);
    assert.match(listRes.stdout, /\.\/usr\/share\/applications\/com\.seaow\.music\.desktop/);
    assert.doesNotMatch(listRes.stdout, /webkit|webview|deno|yt-dlp|\.dll|\.exe/i);

    // Execute the self-extracting launcher in an isolated XDG_DATA_HOME and verify atomic 0700 unpack + OTA prune.
    const xdgData = path.join(work, 'xdg_data');
    const staleBundle = path.join(xdgData, 'Seaow', 'Music', 'bundle', '2.3.0');
    await fs.mkdir(staleBundle, { recursive: true });
    await fs.writeFile(path.join(staleBundle, 'old.txt'), 'stale');

    const runRes = spawnSync(launcherPath, ['--smoke-arg'], {
      encoding: 'utf8',
      timeout: 15_000,
      env: {
        ...process.env,
        XDG_DATA_HOME: xdgData,
        SEAOW_UPDATE_RESTART: '4242',
      },
    });
    assert.equal(runRes.status, 0, `${runRes.stderr}\n${runRes.stdout}`);
    const expectedBin = path.join(xdgData, 'Seaow', 'Music', 'bundle', '2.4.0', 'seaow-music');
    assert.match(runRes.stdout, new RegExp(`RAN:${expectedBin.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\|ARG:--smoke-arg\\|OTA:4242`));

    const targetDirStat = await fs.stat(path.dirname(expectedBin));
    assert.equal(targetDirStat.mode & 0o777, 0o700, 'Extracted bundle directory must have 0700 perms');
    await assert.rejects(fs.access(staleBundle), { code: 'ENOENT' });

    // Refuses bundles containing forbidden files.
    await fs.writeFile(path.join(bundleDir, 'yt-dlp'), 'forbidden');
    const badRes = spawnSync(
      bash,
      [linuxScript, '--version', '2.4.0', '--bundle', bundleDir, '--out', path.join(work, 'bad_out')],
      { encoding: 'utf8' }
    );
    assert.equal(badRes.status, 1);
    assert.match(badRes.stderr, /Refusing forbidden/);
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});

test('flutter_installer.nsi enforces SEAOW_UPDATE_RESTART silent mode before MUI_LANGDLL_DISPLAY and auto-relaunch', async () => {
  const nsi = await fs.readFile(nsiPath, 'utf8');

  assert.match(nsi, /!include\s+"MUI2\.nsh"/);
  assert.match(nsi, /!insertmacro\s+MUI_LANGUAGE\s+"English"/);
  assert.match(nsi, /!insertmacro\s+MUI_LANGUAGE\s+"French"/);
  assert.match(nsi, /\$LOCALAPPDATA\\Programs\\\$\{PRODUCT_NAME\}/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/\$\{APP_EXE\}"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/flutter_windows\.dll"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/seaowcore\.dll"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/libmpv-2\.dll"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/libmpv-source\.txt"/);
  assert.match(nsi, /File\s+\/r\s+"\$\{STAGE_DIR\}\/data\/\*"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/icons\/icon\.ico"/);
  assert.match(nsi, /kernel32::GetCurrentProcessId/);
  assert.match(nsi, /taskkill\.exe"\s+\/F\s+\/T\s+\/FI\s+"PID ne \$2"\s+\/IM\s+\$\{APP_EXE\}/);
  assert.match(nsi, /taskkill\.exe"\s+\/F\s+\/T\s+\/FI\s+"PID ne \$2"\s+\/IM\s+SeaowMusic\.exe/);
  assert.match(nsi, /taskkill\.exe"\s+\/F\s+\/T\s+\/FI\s+"PID ne \$2"\s+\/IM\s+seaowmusic\.exe/);
  assert.doesNotMatch(nsi, /webview2|deno\.exe|yt-dlp/i);

  // Verify ReadEnvStr $R0 "SEAOW_UPDATE_RESTART" -> SetSilent silent appears strictly BEFORE MUI_LANGDLL_DISPLAY.
  const onInitMatch = nsi.match(/Function\s+\.onInit([\s\S]*?)FunctionEnd/);
  assert.ok(onInitMatch, 'Expected .onInit function in flutter_installer.nsi');
  const onInitBody = onInitMatch[1];
  const envIdx = onInitBody.indexOf('ReadEnvStr $R0 "SEAOW_UPDATE_RESTART"');
  const silentIdx = onInitBody.indexOf('SetSilent silent');
  const langIdx = onInitBody.indexOf('!insertmacro MUI_LANGDLL_DISPLAY');
  assert.ok(envIdx >= 0 && silentIdx > envIdx && langIdx > silentIdx,
    'SetSilent silent driven by SEAOW_UPDATE_RESTART must precede MUI_LANGDLL_DISPLAY');

  // Verify OTA relaunch at end of SecInstall.
  const secMatch = nsi.match(/Section\s+"Install"\s+SecInstall([\s\S]*?)SectionEnd/);
  assert.ok(secMatch, 'Expected SecInstall section');
  assert.match(secMatch[1], /Exec\s+'"\$INSTDIR\\\$\{APP_EXE\}"'/);
});

test('build_flutter_windows_nsis.sh builds a full Flutter NSIS setup and refuses forbidden artifacts', async () => {
  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_flutter_nsis_test_'));
  try {
    const bundleDir = await createFakeWindowsBundle(work);
    const outDir = path.join(work, 'out');

    // Refuses forbidden files in bundle or output directory.
    for (const badName of ['WebView2Loader.dll', 'MicrosoftEdgeWebview2Setup.exe', 'deno.exe', 'yt-dlp.exe']) {
      const badBundle = path.join(work, `bad_bundle_${badName}`);
      await fs.cp(bundleDir, badBundle, { recursive: true });
      await fs.writeFile(path.join(badBundle, badName), 'forbidden');
      const rejectBundle = spawnSync(
        bash,
        [winScript, '--bundle', badBundle, '--version', '2.4.0', '--out', path.join(work, `out_${badName}`)],
        { encoding: 'utf8' }
      );
      assert.equal(rejectBundle.status, 1, `Expected refusal for ${badName} in bundle`);
      assert.match(rejectBundle.stderr, /Refusing directory containing forbidden/);

      const dirtyOut = path.join(work, `dirty_out_${badName}`);
      await fs.mkdir(dirtyOut, { recursive: true });
      await fs.writeFile(path.join(dirtyOut, badName), 'forbidden');
      const rejectOut = spawnSync(
        bash,
        [winScript, '--bundle', bundleDir, '--version', '2.4.0', '--out', dirtyOut],
        { encoding: 'utf8' }
      );
      assert.equal(rejectOut.status, 1, `Expected refusal for ${badName} in out dir`);
      assert.match(rejectOut.stderr, /Refusing directory containing forbidden/);
    }

    // Compiles SeaowMusic_2.4.0_x64-setup.exe cleanly with makensis.
    const probeMakensis = spawnSync('makensis', ['-VERSION'], { encoding: 'utf8' });
    assert.equal(probeMakensis.status, 0, 'makensis must be available to verify flutter_installer.nsi');

    const buildRes = spawnSync(
      bash,
      [winScript, '--bundle', bundleDir, '--version', '2.4.0', '--out', outDir],
      { encoding: 'utf8', timeout: 30_000 }
    );
    assert.equal(buildRes.status, 0, `${buildRes.stderr}\n${buildRes.stdout}`);
    const setupPath = path.join(outDir, 'SeaowMusic_2.4.0_x64-setup.exe');
    const stat = await fs.stat(setupPath);
    assert.ok(stat.size > 0, 'Expected non-empty Flutter Windows NSIS installer');

    // Compiles isolated Beta and Nightly Windows NSIS setups with distinct exe/product names.
    for (const [channel, expectedFile] of [
      ['beta', 'SeaowMusic-Beta_2.4.0_x64-setup.exe'],
      ['nightly', 'SeaowMusic-Nightly_2.4.0_x64-setup.exe'],
    ]) {
      const chOut = path.join(work, `out_${channel}`);
      const chRes = spawnSync(
        bash,
        [winScript, '--channel', channel, '--bundle', bundleDir, '--version', '2.4.0', '--out', chOut],
        { encoding: 'utf8', timeout: 30_000 }
      );
      assert.equal(chRes.status, 0, `${chRes.stderr}\n${chRes.stdout}`);
      const chStat = await fs.stat(path.join(chOut, expectedFile));
      assert.ok(chStat.size > 0, `Expected non-empty ${channel} NSIS setup`);
    }
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});

test('build_flutter_linux.sh builds unified single-install beta and nightly .deb packages with per-channel icons', async () => {
  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_flutter_channels_'));
  try {
    const bundleDir = await createFakeLinuxBundle(work);
    for (const channel of ['beta', 'nightly']) {
      const outDir = path.join(work, `out_${channel}`);
      const res = spawnSync(
        bash,
        [linuxScript, '--channel', channel, '--version', '2.5.0', '--bundle', bundleDir, '--out', outDir],
        { encoding: 'utf8', timeout: 30_000 }
      );
      assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);
      const debPath = path.join(outDir, 'SeaowMusic_latest_x86_64.deb');
      const inspectDir = path.join(work, `inspect_${channel}`);
      const extract = spawnSync('dpkg-deb', ['-R', debPath, inspectDir], { encoding: 'utf8' });
      assert.equal(extract.status, 0, extract.stderr);
      const control = await fs.readFile(path.join(inspectDir, 'DEBIAN', 'control'), 'utf8');
      assert.match(control, /^Package: seaow-music$/m);
      const desktop = await fs.readFile(
        path.join(inspectDir, 'usr', 'share', 'applications', 'com.seaow.music.desktop'),
        'utf8'
      );
      assert.match(desktop, /^Name=Seaow Music$/m);
      assert.match(desktop, /^Exec=seaow-music %U$/m);
      assert.match(desktop, /^Icon=seaow-music$/m);
      const packagedIcon = await fs.readFile(
        path.join(inspectDir, 'usr', 'share', 'icons', 'hicolor', '64x64', 'apps', 'seaow-music.png')
      );
      const expectedIcon = await fs.readFile(
        path.join(repository, 'apps/flutter/assets/icons/channels', channel, '64x64.png')
      );
      assert.deepEqual(packagedIcon, expectedIcon);
    }
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});
