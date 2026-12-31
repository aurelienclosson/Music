/**
 * Hermetic automated test suite for the pure-Rust single-process native desktop
 * packaging pipeline (`tools/desktop/build_native_linux.sh`,
 * `tools/desktop/build_native_windows.ps1`, and `tools/desktop/build_native_windows_nsis.sh`).
 *
 * Enforces:
 * - Zero network downloads, privilege escalation, or external runtime bundling.
 * - Immutable source `apps/desktop/native/Cargo.toml` version across all channels.
 * - Unified single-install identity (`seaow-music`, `com.seaow.music`, `Seaow Music`)
 *   with channel-isolated outputs (`release`, `beta`, `nightly`), per-channel icons,
 *   `Depends: libasound2t64 | libasound2, libc6`, and strictly ZERO `libmpv`,
 *   `webkit2gtk`, `WebView2`, `deno`, or `yt-dlp`.
 * - Pure 2-file Windows NSIS installer (`SeaowMusic.exe` + `icons/icon.ico`) with
 *   built-in Symphonia + Opus + WASAPI audio and strict refusal of legacy DLLs.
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

const shellPath = (value) =>
  process.platform === 'win32'
    ? value.replace(/^([A-Za-z]):/, (_match, drive) => `/${drive.toLowerCase()}`).replaceAll('\\', '/')
    : value;

const sha256Hex = (buffer) => createHash('sha256').update(buffer).digest('hex');

const hasSystemDpkgDeb = (() => {
  if (process.platform === 'win32') return false;
  const probe = spawnSync('dpkg-deb', ['--version'], { encoding: 'utf8' });
  return probe.status === 0;
})();

const copiedFiles = [
  'tools/desktop/build_native_linux.sh',
  'tools/desktop/build_native_windows.ps1',
  'apps/desktop/native/Cargo.toml',
  'apps/desktop/shell/icons/32x32.png',
  'apps/desktop/shell/icons/64x64.png',
  'apps/desktop/shell/icons/128x128.png',
  'apps/desktop/shell/icons/128x128@2x.png',
  'apps/desktop/shell/icons/icon.png',
  'apps/flutter/assets/icons/channels/release/32x32.png',
  'apps/flutter/assets/icons/channels/release/64x64.png',
  'apps/flutter/assets/icons/channels/release/128x128.png',
  'apps/flutter/assets/icons/channels/release/128x128@2x.png',
  'apps/flutter/assets/icons/channels/release/icon.png',
  'apps/flutter/assets/icons/channels/beta/32x32.png',
  'apps/flutter/assets/icons/channels/beta/64x64.png',
  'apps/flutter/assets/icons/channels/beta/128x128.png',
  'apps/flutter/assets/icons/channels/beta/128x128@2x.png',
  'apps/flutter/assets/icons/channels/beta/icon.png',
  'apps/flutter/assets/icons/channels/nightly/32x32.png',
  'apps/flutter/assets/icons/channels/nightly/64x64.png',
  'apps/flutter/assets/icons/channels/nightly/128x128.png',
  'apps/flutter/assets/icons/channels/nightly/128x128@2x.png',
  'apps/flutter/assets/icons/channels/nightly/icon.png',
];

const channelExpectations = {
  release: { cliArgs: ['--channel', 'release', '--no-bump'] },
  beta: { cliArgs: ['--channel', 'beta', '--no-bump'] },
  nightly: { cliArgs: ['--channel=nightly'] },
};

function parseCargoVersion(tomlText) {
  const match = tomlText.match(/^\s*version\s*=\s*"([^"]+)"/m);
  assert.ok(match, 'Expected semantic version in apps/desktop/native/Cargo.toml');
  return match[1];
}

async function createNativeFixture() {
  const temporaryRoot = await fs.realpath(os.tmpdir());
  const root = await fs.mkdtemp(path.join(temporaryRoot, 'seaow_native_packaging_'));
  const externalDir = await fs.mkdtemp(path.join(temporaryRoot, 'seaow_native_signing_'));

  const write = async (relative, content, mode = 0o755) => {
    const target = path.join(root, relative);
    await fs.mkdir(path.dirname(target), { recursive: true });
    await fs.writeFile(target, content, { mode });
  };

  for (const relative of copiedFiles) {
    const bytes = await fs.readFile(path.join(repository, relative));
    const execMode = relative.endsWith('.sh') ? 0o755 : 0o644;
    await write(relative, bytes, execMode);
  }

  const manifestPath = path.join(root, 'apps/desktop/native/Cargo.toml');
  const manifestBefore = await fs.readFile(manifestPath, 'utf8');
  const version = parseCargoVersion(manifestBefore);

  await write('apps/desktop/shell/playback/yt-dlp', 'legacy yt-dlp decoy', 0o644);
  await write('apps/desktop/shell/playback/deno', 'legacy deno decoy', 0o644);
  await write('apps/desktop/shell/playback/libmpv-2.dll', 'legacy libmpv decoy', 0o644);

  await write(
    'stubs/uname',
    '#!/usr/bin/env bash\nif [[ "$1" == "-s" ]]; then echo "${TEST_UNAME_S:-Linux}"; else echo "${TEST_UNAME_M:-x86_64}"; fi\n'
  );

  for (const forbiddenCmd of ['curl', 'wget', 'sudo', 'apt-get', 'dnf', 'pacman', 'pnpm', 'tauri']) {
    await write(
      `stubs/${forbiddenCmd}`,
      `#!/usr/bin/env bash\necho "Forbidden external command invoked: ${forbiddenCmd}" >&2\nexit 97\n`
    );
  }

  await write('stubs/cargo', '#!/usr/bin/env bash\nexec node "$TEST_CARGO_HELPER" "$@"\n');
  await write(
    'fake_cargo.mjs',
    `import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = process.env.TEST_ROOT;
const args = process.argv.slice(2);
assert.equal(path.resolve(process.cwd()), path.resolve(root));
assert.deepEqual(args, ['build', '--release', '-p', 'SeaowDesktop', '--bin', 'SeaowMusic']);

const channel = process.env.SEAOW_CHANNEL ?? 'unset';
const targetRoot = process.env.CARGO_TARGET_DIR || path.join(root, 'target');
const releaseDir = path.join(targetRoot, 'release');
fs.mkdirSync(releaseDir, { recursive: true });
const payload = Buffer.from('\\x7fELF_SEAOW_NATIVE_' + channel + '_${version}\\n', 'utf8');
fs.writeFileSync(path.join(releaseDir, 'SeaowMusic'), payload, { mode: 0o755 });
fs.writeFileSync(
  path.join(root, 'cargo_observed.json'),
  JSON.stringify({ args, channel, cwd: process.cwd() }, null, 2)
);
`,
    0o644
  );

  await write('stubs/minisign', '#!/usr/bin/env bash\nexec node "$TEST_MINISIGN_HELPER" "$@"\n');
  await write(
    'fake_minisign.mjs',
    `import fs from 'node:fs';
const args = process.argv.slice(2);
const mIdx = args.indexOf('-Sm');
const sIdx = args.indexOf('-s');
const xIdx = args.indexOf('-x');
if (mIdx === -1 || sIdx === -1 || xIdx === -1) process.exit(2);
const targetFile = args[mIdx + 1];
const keyFile = args[sIdx + 1];
const sigFile = args[xIdx + 1];
const stdinText = fs.readFileSync(0, 'utf8').trim();
fs.writeFileSync(
  sigFile,
  'untrusted comment: fake minisign signature\\nRWS_FAKE_SIG_FOR_' +
    targetFile.split(/[\\\\/]/).pop() +
    '_KEY_' +
    keyFile.split(/[\\\\/]/).pop() +
    '_PASS_' +
    (stdinText ? 'present' : 'empty') +
    '\\n',
  'utf8'
);
`,
    0o644
  );

  if (!hasSystemDpkgDeb) {
    await write('stubs/dpkg-deb', '#!/usr/bin/env bash\nexec node "$TEST_DPKG_HELPER" "$@"\n');
    await write(
      'fake_dpkg_deb.mjs',
      `import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
const args = process.argv.slice(2);
assert.equal(args[0], '--root-owner-group');
assert.equal(args[1], '--build');
const stageDir = args[2];
const outDeb = args[3];
function walk(dir, prefix = '') {
  const entries = [];
  for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
    const rel = prefix ? prefix + '/' + item.name : item.name;
    const full = path.join(dir, item.name);
    if (item.isDirectory()) entries.push(...walk(full, rel));
    else entries.push({ rel, content: fs.readFileSync(full).toString('base64') });
  }
  return entries;
}
const control = fs.readFileSync(path.join(stageDir, 'DEBIAN', 'control'), 'utf8');
const files = walk(stageDir).filter((f) => !f.rel.startsWith('DEBIAN/'));
fs.writeFileSync(outDeb, JSON.stringify({ rootOwnerGroup: true, control, files }), 'utf8');
`,
      0o644
    );
  }

  const runLinux = (cliArgs = [], extraEnv = {}) =>
    spawnSync(
      bash,
      [
        '--noprofile',
        '--norc',
        '-c',
        'export PATH="$TEST_STUBS:$PATH"; chmod +x "$TEST_STUBS"/* "$TEST_SCRIPT"; exec bash "$TEST_SCRIPT" "$@"',
        'bash',
        ...cliArgs,
      ],
      {
        cwd: root,
        encoding: 'utf8',
        timeout: 30_000,
        env: {
          ...process.env,
          SEAOW_MINISIGN_KEY: '',
          SEAOW_MINISIGN_PASSWORD: '',
          TEST_ROOT: root,
          TEST_STUBS: shellPath(path.join(root, 'stubs')),
          TEST_SCRIPT: shellPath(path.join(root, 'tools/desktop/build_native_linux.sh')),
          TEST_CARGO_HELPER: shellPath(path.join(root, 'fake_cargo.mjs')),
          TEST_MINISIGN_HELPER: shellPath(path.join(root, 'fake_minisign.mjs')),
          TEST_DPKG_HELPER: shellPath(path.join(root, 'fake_dpkg_deb.mjs')),
          ...extraEnv,
        },
      }
    );

  const inspectDeb = async (debPath) => {
    if (hasSystemDpkgDeb) {
      const infoRes = spawnSync('dpkg-deb', ['--info', debPath], { encoding: 'utf8' });
      assert.equal(infoRes.status, 0, infoRes.stderr);
      const listRes = spawnSync('dpkg-deb', ['--contents', debPath], { encoding: 'utf8' });
      assert.equal(listRes.status, 0, listRes.stderr);
      const extractDir = path.join(root, `deb_extract_${Math.random().toString(36).slice(2)}`);
      const extractRes = spawnSync('dpkg-deb', ['--extract', debPath, extractDir], { encoding: 'utf8' });
      assert.equal(extractRes.status, 0, extractRes.stderr);
      return { controlText: infoRes.stdout, contentsListing: listRes.stdout, extractDir };
    }
    const parsed = JSON.parse(await fs.readFile(debPath, 'utf8'));
    assert.equal(parsed.rootOwnerGroup, true);
    const extractDir = path.join(root, `deb_extract_${Math.random().toString(36).slice(2)}`);
    for (const entry of parsed.files) {
      const dest = path.join(extractDir, entry.rel);
      await fs.mkdir(path.dirname(dest), { recursive: true });
      await fs.writeFile(dest, Buffer.from(entry.content, 'base64'));
    }
    return {
      controlText: parsed.control,
      contentsListing: parsed.files.map((f) => `root/root ./${f.rel}`).join('\n'),
      extractDir,
    };
  };

  const cleanup = async () => {
    for (const dir of [root, externalDir]) {
      const resolved = await fs.realpath(dir);
      if (!resolved.startsWith(temporaryRoot + path.sep)) {
        throw new Error(`Refusing to delete directory outside os.tmpdir(): ${resolved}`);
      }
      await fs.rm(resolved, { recursive: true, force: true });
    }
  };

  return { root, externalDir, version, manifestBefore, runLinux, inspectDeb, cleanup };
}

for (const [channel, expected] of Object.entries(channelExpectations)) {
  test(`build_native_linux.sh packages ${channel} with canonical SeaowMusic, GTK3/Cairo/Pango/ALSA Depends, and zero iced/wgpu/libmpv/WebKit2GTK/Deno/yt-dlp`, async () => {
    const fx = await createNativeFixture();
    try {
      const res = fx.runLinux(expected.cliArgs);
      assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);

      const manifestAfter = await fs.readFile(path.join(fx.root, 'apps/desktop/native/Cargo.toml'), 'utf8');
      assert.equal(manifestAfter, fx.manifestBefore);

      const observedCargo = JSON.parse(await fs.readFile(path.join(fx.root, 'cargo_observed.json'), 'utf8'));
      assert.deepEqual(observedCargo.args, ['build', '--release', '-p', 'SeaowDesktop', '--bin', 'SeaowMusic']);
      assert.equal(observedCargo.channel, channel);

      const outDir = path.join(fx.root, 'apps/desktop/assets/linux/out_native', channel);
      const debName = `SeaowMusic_${fx.version}_x86_64.deb`;
      const runName = `SeaowMusic_${fx.version}_x86_64.run`;
      const standaloneBytes = await fs.readFile(path.join(outDir, 'SeaowMusic'));
      const debPath = path.join(outDir, debName);
      const debBytes = await fs.readFile(debPath);
      const runPath = path.join(outDir, runName);
      const runBytes = await fs.readFile(runPath);
      const sumsText = (await fs.readFile(path.join(outDir, 'SHA256SUMS'), 'utf8')).trim();
      const sumsMap = new Map(sumsText.split(/\r?\n/).map((line) => {
        const [digest, fileName] = line.trim().split(/\s+/);
        return [fileName, digest];
      }));
      assert.equal(sumsMap.get(debName), sha256Hex(debBytes));
      assert.equal(sumsMap.get(runName), sha256Hex(runBytes));
      assert.equal(sumsMap.get('SeaowMusic'), sha256Hex(standaloneBytes));

      const debInfo = await fx.inspectDeb(debPath);
      assert.match(debInfo.controlText, /Package:\s*seaowmusic\b/);
      assert.match(debInfo.controlText, /Replaces:\s*seaow-music\b/);
      assert.match(debInfo.controlText, /Architecture:\s*amd64\b/);
      assert.match(debInfo.controlText, /Depends:.*libgtk-3-0.*libcairo2.*libpango-1\.0-0.*libpangocairo-1\.0-0.*libfontconfig1.*libasound2.*libc6/);
      assert.doesNotMatch(debInfo.controlText, /libmpv|webkit2gtk|webview|deno|yt-dlp|\biced\b|\bwgpu\b/i);
      assert.doesNotMatch(debInfo.contentsListing, /libmpv|webkit2gtk|webview|deno|yt-dlp|\.dll|\.exe/i);
      assert.match(debInfo.contentsListing, /root\/root/);
      assert.match(debInfo.contentsListing, /usr\/bin\/SeaowMusic\b/);

      const desktopEntry = await fs.readFile(
        path.join(debInfo.extractDir, 'usr/share/applications/com.seaow.music.desktop'),
        'utf8'
      );
      assert.match(desktopEntry, /^Name=Seaow Music$/m);
      assert.match(desktopEntry, /^Exec=SeaowMusic %U$/m);
      assert.match(desktopEntry, /^Icon=SeaowMusic$/m);
      assert.match(desktopEntry, /^StartupWMClass=com\.seaow\.music$/m);
      assert.doesNotMatch(desktopEntry, /mpv/i);

      // Packaged 64x64 icon must match the channel-specific icon byte-for-byte.
      const packagedIcon = await fs.readFile(
        path.join(debInfo.extractDir, 'usr/share/icons/hicolor/64x64/apps/SeaowMusic.png')
      );
      const expectedIcon = await fs.readFile(
        path.join(fx.root, `apps/flutter/assets/icons/channels/${channel}/64x64.png`)
      );
      assert.deepEqual(packagedIcon, expectedIcon);

      // Verify universal zero-root .run installer (Bazzite/SteamOS/Fedora/Arch/Debian/Ubuntu).
      const fakeHome = path.join(fx.root, `fake_home_${channel}`);
      await fs.mkdir(fakeHome, { recursive: true });
      const installRes = spawnSync('sh', [shellPath(runPath), '--no-launch'], {
        encoding: 'utf8',
        env: {
          ...process.env,
          HOME: fakeHome,
          XDG_DATA_HOME: path.join(fakeHome, '.local/share'),
          XDG_BIN_HOME: path.join(fakeHome, '.local/bin'),
        },
      });
      assert.equal(installRes.status, 0, `${installRes.stderr}\n${installRes.stdout}`);
      const installedBin = await fs.readFile(path.join(fakeHome, '.local/bin/SeaowMusic'));
      assert.deepEqual(installedBin, standaloneBytes);
      const installedRunIcon = await fs.readFile(
        path.join(fakeHome, '.local/share/icons/hicolor/64x64/apps/SeaowMusic.png')
      );
      assert.deepEqual(installedRunIcon, expectedIcon);
      const installedDesktop = await fs.readFile(
        path.join(fakeHome, '.local/share/applications/com.seaow.music.desktop'),
        'utf8'
      );
      assert.match(installedDesktop, /^StartupWMClass=com\.seaow\.music$/m);
      assert.match(installedDesktop, /^Icon=SeaowMusic$/m);

      const uninstallRes = spawnSync('sh', [shellPath(runPath), '--uninstall'], {
        encoding: 'utf8',
        env: {
          ...process.env,
          HOME: fakeHome,
          XDG_DATA_HOME: path.join(fakeHome, '.local/share'),
          XDG_BIN_HOME: path.join(fakeHome, '.local/bin'),
        },
      });
      assert.equal(uninstallRes.status, 0, `${uninstallRes.stderr}\n${uninstallRes.stdout}`);
      await assert.rejects(() => fs.stat(path.join(fakeHome, '.local/bin/SeaowMusic')));
      await assert.rejects(() =>
        fs.stat(path.join(fakeHome, '.local/share/applications/com.seaow.music.desktop'))
      );
    } finally {
      await fx.cleanup();
    }
  });
}

test('build_native_linux.sh defaults to nightly channel and supports out-of-tree SEAOW_MINISIGN_KEY signing', async () => {
  const fx = await createNativeFixture();
  try {
    const outOfTreeKey = path.join(fx.externalDir, 'operator_minisign.key');
    await fs.writeFile(outOfTreeKey, 'FAKE_OUT_OF_TREE_PRIVATE_KEY\n', { mode: 0o600 });

    const res = fx.runLinux([], {
      SEAOW_MINISIGN_KEY: outOfTreeKey,
      SEAOW_MINISIGN_PASSWORD: 'ephemeral_test_passphrase',
    });
    assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);

    const outDir = path.join(fx.root, 'apps/desktop/assets/linux/out_native/nightly');
    const sumsText = await fs.readFile(path.join(outDir, 'SHA256SUMS'), 'utf8');
    assert.match(sumsText, /\bSeaowMusic\.sig\b/);
    assert.match(sumsText, new RegExp(`SeaowMusic_${fx.version.replaceAll('.', '\\.')}_x86_64\\.deb\\.sig`));
    assert.match(sumsText, new RegExp(`SeaowMusic_${fx.version.replaceAll('.', '\\.')}_x86_64\\.run\\.sig`));
  } finally {
    await fx.cleanup();
  }
});

test('build_native_linux.sh rejects invalid arguments, non-x86_64 hosts, and in-repo signing keys', async () => {
  const fx = await createNativeFixture();
  try {
    for (const [args, pattern] of [
      [['--channel', 'invalid'], /Invalid channel/],
      [['--channel'], /--channel requires/],
      [['--channel', 'beta', '--channel', 'release'], /more than once/],
      [['--unknown-option'], /Unknown option/],
    ]) {
      const res = fx.runLinux(args);
      assert.equal(res.status, 2);
      assert.match(res.stderr, pattern);
    }
    const wrongArch = fx.runLinux(['--channel', 'nightly'], { TEST_UNAME_M: 'aarch64' });
    assert.equal(wrongArch.status, 1);

    const inRepoKey = path.join(fx.root, 'leaked.key');
    await fs.writeFile(inRepoKey, 'FORBIDDEN_IN_REPO_KEY\n', { mode: 0o600 });
    const badKeyRes = fx.runLinux(['--channel', 'nightly'], { SEAOW_MINISIGN_KEY: inRepoKey });
    assert.equal(badKeyRes.status, 1);
    assert.match(badKeyRes.stderr, /Refusing in-repository signing key/);
  } finally {
    await fx.cleanup();
  }
});

test('build_native_windows.ps1 enforces zero-libmpv single-exe SeaowMusic build and excludes legacy bloat', async () => {
  const ps1 = await fs.readFile(path.join(repository, 'tools/desktop/build_native_windows.ps1'), 'utf8');
  assert.match(ps1, /\[ValidateSet\('release',\s*'beta',\s*'nightly'\)\]\[string\]\$Channel\s*=\s*'nightly'/);
  assert.match(ps1, /cargo\s+build\s+--release\s+-p\s+SeaowDesktop\s+--bin\s+SeaowMusic/);
  assert.doesNotMatch(ps1, /Required libmpv-2\.dll not found/);
  for (const forbidden of ['libmpv-2.dll', 'mpv-2.dll', 'WebView2Loader.dll', 'deno.exe', 'yt-dlp.exe']) {
    assert.ok(ps1.includes(`'${forbidden}'`), `must guard against ${forbidden}`);
  }
});

test('build_native_windows_nsis.sh and native_installer.nsi build a 2-file pure-Rust SeaowMusic.exe NSIS setup and remove legacy seaow-music.exe', async () => {
  const nsiPath = path.join(repository, 'tools/desktop/native_installer.nsi');
  const scriptPath = path.join(repository, 'tools/desktop/build_native_windows_nsis.sh');
  const nsi = await fs.readFile(nsiPath, 'utf8');

  assert.match(nsi, /!include\s+"MUI2\.nsh"/);
  assert.match(nsi, /!define\s+APP_EXE\s+"SeaowMusic\.exe"/);
  assert.match(nsi, /AutoCloseWindow\s+true/);
  assert.doesNotMatch(nsi, /MUI_PAGE_WELCOME|MUI_PAGE_DIRECTORY|MUI_PAGE_FINISH|MUI_LANGDLL_DISPLAY/);
  assert.match(nsi, /Exec\s+'"\$INSTDIR\\\$\{APP_EXE\}"'/);
  assert.match(nsi, /SEAOW_UPDATE_RESTART/);
  assert.match(nsi, /GetCurrentProcessId/);
  assert.match(nsi, /\/FI\s+"PID ne \$2"\s+\/IM\s+\$\{APP_EXE\}/);
  assert.match(nsi, /Delete\s+"\$INSTDIR\\seaow-music\.exe"/);
  assert.match(nsi, /Delete\s+"\$INSTDIR\\\*\.dll"/);
  assert.match(nsi, /RMDir\s+\/r\s+"\$INSTDIR\\data"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/\$\{APP_EXE\}"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/icons\/icon\.ico"/);
  assert.doesNotMatch(nsi, /File\s+.*libmpv/i);
  assert.doesNotMatch(nsi, /webview2|deno\.exe|yt-dlp/i);

  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_nsis_test_'));
  try {
    const exeFile = path.join(work, 'SeaowMusic.exe');
    const outDir = path.join(work, 'out');
    await fs.writeFile(exeFile, 'MZ_FAKE_PURE_RUST_EXE');

    for (const badName of ['libmpv-2.dll', 'WebView2Loader.dll', 'deno.exe', 'yt-dlp.exe']) {
      const badFile = path.join(work, badName);
      await fs.writeFile(badFile, 'forbidden');
      const rejectArg = spawnSync(
        bash,
        [shellPath(scriptPath), '--exe', shellPath(badFile), '--version', '2.4.11', '--out', shellPath(outDir)],
        { encoding: 'utf8' }
      );
      assert.equal(rejectArg.status, 1, `Expected refusal for ${badName}`);
      assert.match(rejectArg.stderr, /Refusing forbidden/);
    }

    const probeMakensis = spawnSync('makensis', ['-VERSION'], { encoding: 'utf8' });
    if (probeMakensis.status === 0) {
      const buildRes = spawnSync(
        bash,
        [
          shellPath(scriptPath),
          '--exe',
          shellPath(exeFile),
          '--channel',
          'nightly',
          '--version',
          '2.4.11',
          '--out',
          shellPath(outDir),
        ],
        { encoding: 'utf8', timeout: 30_000 }
      );
      assert.equal(buildRes.status, 0, `${buildRes.stderr}\n${buildRes.stdout}`);
      const stat = await fs.stat(path.join(outDir, 'SeaowMusic_2.4.11_x64-setup.exe'));
      assert.ok(stat.size > 0);
    }
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});

test('deploy_updates.mjs points windows-x86_64 OTA manifest to signed NSIS setup exe with sha256', async () => {
  const deployUpdates = await import('../deploy_updates.mjs');
  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_deploy_ota_'));
  try {
    const exe = path.join(work, 'SeaowMusic.exe');
    const setup = path.join(work, 'SeaowMusic_2.5.0-nightly.2_x64-setup.exe');
    const linuxBin = path.join(work, 'SeaowMusic');
    await fs.writeFile(exe, 'MZ_EXE_PAYLOAD');
    await fs.writeFile(`${exe}.sig`, 'sig-standalone-exe\n');
    await fs.writeFile(setup, 'MZ_NSIS_SETUP_PAYLOAD');
    await fs.writeFile(`${setup}.sig`, 'sig-nsis-setup\n');
    await fs.writeFile(linuxBin, '\x7fELF_LINUX_PAYLOAD');
    await fs.writeFile(`${linuxBin}.sig`, 'sig-linux-bin\n');
    const future = new Date(Date.now() + 2000);
    for (const sig of [`${exe}.sig`, `${setup}.sig`, `${linuxBin}.sig`]) {
      await fs.utimes(sig, future, future);
    }

    const win = deployUpdates.resolveWindowsArtifacts({
      channel: 'nightly',
      version: '2.5.0-nightly.2',
      windowsDir: work,
      required: true,
    });
    const lin = deployUpdates.resolveLinuxArtifacts({
      channel: 'nightly',
      version: '2.5.0-nightly.2',
      linuxDir: work,
      required: true,
    });
    const platforms = deployUpdates.buildPlatformEntries({
      channel: 'nightly',
      version: '2.5.0-nightly.2',
      windows: win,
      linux: lin,
    });

    assert.equal(platforms['windows-x86_64'].signature, 'sig-nsis-setup');
    assert.match(platforms['windows-x86_64'].url, /\/updates\/nightly\/2\.5\.0-nightly\.2\/SeaowMusic_2\.5\.0-nightly\.2_x64-setup\.exe$/);
    assert.equal(platforms['windows-x86_64'].sha256, sha256Hex(Buffer.from('MZ_NSIS_SETUP_PAYLOAD')));

    assert.equal(platforms['linux-x86_64'].signature, 'sig-linux-bin');
    assert.match(platforms['linux-x86_64'].url, /\/updates\/nightly\/2\.5\.0-nightly\.2\/SeaowMusic$/);
    assert.equal(platforms['linux-x86_64'].sha256, sha256Hex(Buffer.from('\x7fELF_LINUX_PAYLOAD')));
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});
