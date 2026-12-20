/**
 * Hermetic automated test suite for the Stage 3 Tier B single-process native desktop
 * packaging pipeline (`tools/desktop/build_native_linux.sh` and
 * `tools/desktop/build_native_windows.ps1`).
 *
 * Enforces:
 * - Zero network downloads, privilege escalation, or external runtime bundling
 *   (`curl`, `wget`, `sudo`, `apt-get`, `pnpm`, and `tauri` are forbidden).
 * - Immutable source `apps/desktop/native/Cargo.toml` version across all channels.
 * - Channel-isolated Linux `.deb` and standalone native binary generation for
 *   `ptb`, `canary`, and `release` with `Depends: libmpv2 | libmpv1, libc6` and
 *   strictly zero `webkit2gtk`, `WebView2`, `deno`, or `yt-dlp` dependencies.
 * - Windows PowerShell packaging static invariants (pure-Rust `seaowdesktop` build,
 *   verified `libmpv-2.dll` staging, strict exclusion of `WebView2Loader.dll`,
 *   `MicrosoftEdgeWebview2Setup.exe`, `deno.exe`, and `yt-dlp.exe`, out-of-tree
 *   `SEAOW_MINISIGN_KEY` signing guard, and `SHA256SUMS` emission).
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
];

const channelExpectations = {
  ptb: {
    cliArgs: ['--channel', 'ptb', '--no-bump'],
    pkgName: 'seaow-music-ptb',
    binaryName: 'seaow-music-ptb',
    desktopId: 'com.seaow.music.ptb',
    displayName: 'Seaow Music PTB',
  },
  canary: {
    cliArgs: ['--channel=canary'],
    pkgName: 'seaow-music-canary',
    binaryName: 'seaow-music-canary',
    desktopId: 'com.seaow.music.canary',
    displayName: 'Seaow Music Canary',
  },
  release: {
    cliArgs: ['--channel', 'release', '--no-bump'],
    pkgName: 'seaow-music',
    binaryName: 'seaow-music',
    desktopId: 'com.seaow.music',
    displayName: 'Seaow Music',
  },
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

  // Plant transitional decoy files that must remain completely untouched and excluded.
  await write('apps/desktop/shell/playback/yt-dlp', 'legacy yt-dlp decoy', 0o644);
  await write('apps/desktop/shell/playback/deno', 'legacy deno decoy', 0o644);
  await write('apps/desktop/shell/playback/yt-dlp.exe', 'legacy Windows yt-dlp decoy', 0o644);
  await write('apps/desktop/shell/playback/deno.exe', 'legacy Windows deno decoy', 0o644);
  await write('apps/desktop/shell/playback/WebView2Loader.dll', 'legacy WebView2 decoy', 0o644);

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

  await write(
    'stubs/cargo',
    '#!/usr/bin/env bash\nexec node "$TEST_CARGO_HELPER" "$@"\n'
  );
  await write(
    'fake_cargo.mjs',
    `import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = process.env.TEST_ROOT;
const args = process.argv.slice(2);
assert.equal(path.resolve(process.cwd()), path.resolve(root));
assert.deepEqual(args, ['build', '--release', '-p', 'seaowdesktop', '--bin', 'seaowmusic']);

const channel = process.env.SEAOW_CHANNEL ?? 'unset';
const targetRoot = process.env.CARGO_TARGET_DIR || path.join(root, 'target');
const releaseDir = path.join(targetRoot, 'release');
fs.mkdirSync(releaseDir, { recursive: true });
const payload = Buffer.from('\\x7fELF_SEAOW_NATIVE_' + channel + '_${version}\\n', 'utf8');
fs.writeFileSync(path.join(releaseDir, 'seaowmusic'), payload, { mode: 0o755 });
fs.writeFileSync(
  path.join(root, 'cargo_observed.json'),
  JSON.stringify({ args, channel, cwd: process.cwd() }, null, 2)
);
`,
    0o644
  );

  await write(
    'stubs/minisign',
    '#!/usr/bin/env bash\nexec node "$TEST_MINISIGN_HELPER" "$@"\n'
  );
  await write(
    'fake_minisign.mjs',
    `import fs from 'node:fs';
const args = process.argv.slice(2);
const mIdx = args.indexOf('-Sm');
const sIdx = args.indexOf('-s');
const xIdx = args.indexOf('-x');
if (mIdx === -1 || sIdx === -1 || xIdx === -1) {
  console.error('Unexpected minisign arguments:', args);
  process.exit(2);
}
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
    await write(
      'stubs/dpkg-deb',
      '#!/usr/bin/env bash\nexec node "$TEST_DPKG_HELPER" "$@"\n'
    );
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
      const extractRes = spawnSync('dpkg-deb', ['--extract', debPath, extractDir], {
        encoding: 'utf8',
      });
      assert.equal(extractRes.status, 0, extractRes.stderr);
      return {
        controlText: infoRes.stdout,
        contentsListing: listRes.stdout,
        extractDir,
        usedRealDpkgDeb: true,
      };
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
      usedRealDpkgDeb: false,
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
  test(`build_native_linux.sh packages ${channel} with libmpv dependency and zero WebKit2GTK/Deno/yt-dlp`, async () => {
    const fx = await createNativeFixture();
    try {
      const res = fx.runLinux(expected.cliArgs);
      assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);

      // Verify Cargo.toml was never mutated.
      const manifestAfter = await fs.readFile(
        path.join(fx.root, 'apps/desktop/native/Cargo.toml'),
        'utf8'
      );
      assert.equal(manifestAfter, fx.manifestBefore);

      // Verify Cargo invocation.
      const observedCargo = JSON.parse(
        await fs.readFile(path.join(fx.root, 'cargo_observed.json'), 'utf8')
      );
      assert.deepEqual(observedCargo.args, [
        'build',
        '--release',
        '-p',
        'seaowdesktop',
        '--bin',
        'seaowmusic',
      ]);
      assert.equal(observedCargo.channel, channel);

      const outDir = path.join(fx.root, 'apps/desktop/assets/linux/out_native', channel);
      const standalonePath = path.join(outDir, 'seaow-music-native-linux-x86_64');
      const debPath = path.join(outDir, 'SeaowMusicNative_latest_x86_64.deb');
      const sumsPath = path.join(outDir, 'SHA256SUMS');

      const standaloneBytes = await fs.readFile(standalonePath);
      assert.equal(
        standaloneBytes.toString('utf8'),
        `\x7fELF_SEAOW_NATIVE_${channel}_${fx.version}\n`
      );
      if (process.platform !== 'win32') {
        const st = await fs.stat(standalonePath);
        assert.equal(st.mode & 0o111, 0o111, 'Standalone native binary must be executable');
      }

      const debBytes = await fs.readFile(debPath);
      assert.ok(debBytes.length > 0, 'Expected non-empty .deb deliverable');

      // Verify SHA256SUMS entries match actual file digests.
      const sumsText = (await fs.readFile(sumsPath, 'utf8')).trim();
      const sumsMap = new Map(
        sumsText.split(/\r?\n/).map((line) => {
          const [digest, fileName] = line.trim().split(/\s+/);
          return [fileName, digest];
        })
      );
      assert.equal(sumsMap.get('SeaowMusicNative_latest_x86_64.deb'), sha256Hex(debBytes));
      assert.equal(sumsMap.get('seaow-music-native-linux-x86_64'), sha256Hex(standaloneBytes));

      // Inspect .deb control metadata and file payload.
      const debInfo = await fx.inspectDeb(debPath);
      assert.match(debInfo.controlText, new RegExp(`Package:\\s*${expected.pkgName}\\b`));
      assert.match(debInfo.controlText, new RegExp(`Version:\\s*${fx.version.replaceAll('.', '\\.')}\\b`));
      assert.match(debInfo.controlText, /Architecture:\s*amd64\b/);
      assert.match(debInfo.controlText, /Depends:\s*libmpv2\s*\|\s*libmpv1,\s*libc6\b/);

      // Strict zero-WebKit2GTK / zero-WebView / zero-Deno / zero-yt-dlp assertions.
      assert.doesNotMatch(debInfo.controlText, /webkit2gtk|webview|deno|yt-dlp/i);
      assert.doesNotMatch(debInfo.contentsListing, /webkit2gtk|webview|deno|yt-dlp|\.dll|\.exe/i);
      assert.match(debInfo.contentsListing, /root\/root/);

      const packagedBin = await fs.readFile(
        path.join(debInfo.extractDir, 'usr/bin', expected.binaryName),
        'utf8'
      );
      assert.equal(packagedBin, `\x7fELF_SEAOW_NATIVE_${channel}_${fx.version}\n`);

      const desktopEntry = await fs.readFile(
        path.join(debInfo.extractDir, 'usr/share/applications', `${expected.desktopId}.desktop`),
        'utf8'
      );
      assert.match(desktopEntry, new RegExp(`^Name=${expected.displayName}$`, 'm'));
      assert.match(desktopEntry, new RegExp(`^Exec=${expected.binaryName} %U$`, 'm'));
      assert.match(desktopEntry, new RegExp(`^Icon=${expected.binaryName}$`, 'm'));
      assert.match(desktopEntry, new RegExp(`^StartupWMClass=${expected.binaryName}$`, 'm'));

      for (const size of ['32x32', '64x64', '128x128', '256x256', '512x512']) {
        const iconStat = await fs.stat(
          path.join(
            debInfo.extractDir,
            'usr/share/icons/hicolor',
            size,
            'apps',
            `${expected.binaryName}.png`
          )
        );
        assert.ok(iconStat.size > 0, `Missing packaged ${size} hicolor icon`);
      }
    } finally {
      await fx.cleanup();
    }
  });
}

test('build_native_linux.sh defaults to ptb channel and supports out-of-tree SEAOW_MINISIGN_KEY signing', async () => {
  const fx = await createNativeFixture();
  try {
    const outOfTreeKey = path.join(fx.externalDir, 'operator_minisign.key');
    await fs.writeFile(outOfTreeKey, 'FAKE_OUT_OF_TREE_PRIVATE_KEY\n', { mode: 0o600 });

    const res = fx.runLinux([], {
      SEAOW_MINISIGN_KEY: outOfTreeKey,
      SEAOW_MINISIGN_PASSWORD: 'ephemeral_test_passphrase',
    });
    assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);

    const outDir = path.join(fx.root, 'apps/desktop/assets/linux/out_native/ptb');
    const binSig = await fs.readFile(
      path.join(outDir, 'seaow-music-native-linux-x86_64.sig'),
      'utf8'
    );
    const debSig = await fs.readFile(
      path.join(outDir, 'SeaowMusicNative_latest_x86_64.deb.sig'),
      'utf8'
    );
    assert.match(binSig, /PASS_present/);
    assert.match(debSig, /PASS_present/);

    const sumsText = await fs.readFile(path.join(outDir, 'SHA256SUMS'), 'utf8');
    assert.match(sumsText, /seaow-music-native-linux-x86_64\.sig/);
    assert.match(sumsText, /SeaowMusicNative_latest_x86_64\.deb\.sig/);
  } finally {
    await fx.cleanup();
  }
});

test('build_native_linux.sh rejects invalid CLI arguments, non-x86_64 hosts, and in-repo signing keys before building', async () => {
  const fx = await createNativeFixture();
  try {
    const invalidCases = [
      { args: ['--channel', 'nightly'], code: 2, pattern: /Invalid channel/ },
      { args: ['--channel'], code: 2, pattern: /--channel requires/ },
      { args: ['--channel', 'ptb', '--channel', 'release'], code: 2, pattern: /more than once/ },
      { args: ['--unknown-option'], code: 2, pattern: /Unknown option/ },
      { args: ['ptb', 'release'], code: 2, pattern: /Unexpected positional argument/ },
    ];

    for (const item of invalidCases) {
      const res = fx.runLinux(item.args);
      assert.equal(res.status, item.code, `Expected exit ${item.code} for ${item.args.join(' ')}`);
      assert.match(res.stderr, item.pattern);
    }

    const wrongArch = fx.runLinux(['--channel', 'ptb'], { TEST_UNAME_M: 'aarch64' });
    assert.equal(wrongArch.status, 1);
    assert.match(wrongArch.stderr, /requires Linux x86_64/);

    const inRepoKey = path.join(fx.root, 'leaked.key');
    await fs.writeFile(inRepoKey, 'FORBIDDEN_IN_REPO_KEY\n', { mode: 0o600 });
    const badKeyRes = fx.runLinux(['--channel', 'ptb'], { SEAOW_MINISIGN_KEY: inRepoKey });
    assert.equal(badKeyRes.status, 1);
    assert.match(badKeyRes.stderr, /Refusing in-repository signing key/);

    // None of the rejected invocations may execute cargo.
    await assert.rejects(fs.access(path.join(fx.root, 'cargo_observed.json')), { code: 'ENOENT' });
  } finally {
    await fx.cleanup();
  }
});

test('build_native_windows.ps1 enforces pure-Rust build, libmpv-2.dll staging, and strict WebView2/Deno/yt-dlp exclusion', async () => {
  const ps1Path = path.join(repository, 'tools/desktop/build_native_windows.ps1');
  const ps1 = await fs.readFile(ps1Path, 'utf8');

  // CLI parameters & channel isolation.
  assert.match(ps1, /\[ValidateSet\('ptb',\s*'canary',\s*'release'\)\]\[string\]\$Channel\s*=\s*'ptb'/);
  assert.match(ps1, /\[switch\]\$NoBump\b/);
  assert.match(ps1, /apps\\desktop\\assets\\windows\\out_native\\\$Channel/);

  // Pure-Rust Tier B single-process compilation and immutable Cargo.toml hash check.
  assert.match(ps1, /cargo\s+build\s+--release\s+-p\s+seaowdesktop\s+--bin\s+seaowmusic/);
  assert.match(ps1, /\$manifestHashBefore\s*-ne\s*\$manifestHashAfter/);
  assert.doesNotMatch(ps1, /tauri\.cmd|tauri\.conf\.json|pnpm\s+build|WriteAllText\(\$cargoFile/);

  // Channel executable naming & required libmpv-2.dll verification.
  assert.match(ps1, /'release'\s*\{\s*'SeaowMusic\.exe'\s*\}/);
  assert.match(ps1, /'ptb'\s*\{\s*'SeaowMusic-PTB\.exe'\s*\}/);
  assert.match(ps1, /'canary'\s*\{\s*'SeaowMusic-Canary\.exe'\s*\}/);
  assert.match(ps1, /Required libmpv-2\.dll not found/);
  assert.match(ps1, /Copy-Item\s+-LiteralPath\s+\$resolvedLibMpv\s+-Destination\s+\$stagedDllPath\s+-Force/);

  // Strict exclusion and refusal of WebView2, Deno, and yt-dlp runtime bloat.
  for (const forbidden of [
    'WebView2Loader.dll',
    'MicrosoftEdgeWebview2Setup.exe',
    'deno.exe',
    'yt-dlp.exe',
  ]) {
    assert.ok(
      ps1.includes(`'${forbidden}'`),
      `build_native_windows.ps1 must explicitly guard against ${forbidden}`
    );
  }
  assert.match(ps1, /Assert-ZeroForbiddenArtifacts\s+\$outDir/);

  // Optional out-of-tree SEAOW_MINISIGN_KEY signing & SHA-256 manifest emission.
  assert.match(ps1, /SEAOW_MINISIGN_KEY/);
  assert.match(ps1, /Refusing in-repository signing key/);
  assert.match(ps1, /Get-FileHash\s+-LiteralPath\s+\$artifactPath\s+-Algorithm\s+SHA256/);
  assert.match(ps1, /SHA256SUMS/);
});

test('build_native_linux.sh honors isolated CARGO_TARGET_DIR and SOURCE_DATE_EPOCH while ignoring transitional playback decoys', async () => {
  const fx = await createNativeFixture();
  try {
    const isolatedTarget = path.join(fx.externalDir, 'custom_cargo_target');
    const res = fx.runLinux(['--channel', 'ptb', '--no-bump'], {
      CARGO_TARGET_DIR: isolatedTarget,
      SOURCE_DATE_EPOCH: '1766160000',
    });
    assert.equal(res.status, 0, `${res.stderr}\n${res.stdout}`);

    const builtInCustomTarget = await fs.readFile(
      path.join(isolatedTarget, 'release/seaowmusic'),
      'utf8'
    );
    assert.equal(builtInCustomTarget, `\x7fELF_SEAOW_NATIVE_ptb_${fx.version}\n`);

    const outDir = path.join(fx.root, 'apps/desktop/assets/linux/out_native/ptb');
    const outEntries = (await fs.readdir(outDir)).sort();
    assert.deepEqual(outEntries, [
      'SHA256SUMS',
      'SeaowMusicNative_latest_x86_64.deb',
      'seaow-music-native-linux-x86_64',
    ]);

    // Verify transitional playback decoys were never modified or made executable.
    const decoyText = await fs.readFile(
      path.join(fx.root, 'apps/desktop/shell/playback/deno'),
      'utf8'
    );
    assert.equal(decoyText, 'legacy deno decoy');
  } finally {
    await fx.cleanup();
  }
});

test('build_native_windows_nsis.sh and native_installer.nsi build a clean NSIS setup and refuse forbidden files', async () => {
  const nsiPath = path.join(repository, 'tools/desktop/native_installer.nsi');
  const scriptPath = path.join(repository, 'tools/desktop/build_native_windows_nsis.sh');
  const nsi = await fs.readFile(nsiPath, 'utf8');

  // Verify French + English MUI2, per-user LocalAppData install, process stop, launch on finish, and zero legacy bloat.
  assert.match(nsi, /!include\s+"MUI2\.nsh"/);
  assert.match(nsi, /!insertmacro\s+MUI_LANGUAGE\s+"English"/);
  assert.match(nsi, /!insertmacro\s+MUI_LANGUAGE\s+"French"/);
  assert.match(nsi, /\$LOCALAPPDATA\\Programs\\\$\{PRODUCT_NAME\}/);
  assert.match(nsi, /taskkill\.exe"\s+\/F(?:\s+\/T)?\s+\/IM\s+\$\{APP_EXE\}/);
  assert.match(nsi, /taskkill\.exe"\s+\/F(?:\s+\/T)?\s+\/IM\s+SeaowMusic\.exe/);
  assert.match(nsi, /MUI_FINISHPAGE_RUN\s+"\$INSTDIR\\\$\{APP_EXE\}"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/\$\{APP_EXE\}"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/libmpv-2\.dll"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/libmpv-source\.txt"/);
  assert.match(nsi, /File\s+"\$\{STAGE_DIR\}\/icons\/icon\.ico"/);
  assert.doesNotMatch(nsi, /webview2|deno\.exe|yt-dlp/i);

  const tmpRoot = await fs.realpath(os.tmpdir());
  const work = await fs.mkdtemp(path.join(tmpRoot, 'seaow_nsis_test_'));
  try {
    const exeFile = path.join(work, 'seaow-music.exe');
    const mpvFile = path.join(work, 'libmpv-2.dll');
    const srcFile = path.join(work, 'libmpv-source.txt');
    const outDir = path.join(work, 'out');
    await fs.writeFile(exeFile, 'MZ_FAKE_NATIVE_EXE');
    await fs.writeFile(mpvFile, 'MZ_FAKE_LIBMPV_DLL');
    await fs.writeFile(srcFile, 'libmpv LGPL source notice\n');

    // Refuses forbidden files passed directly or lurking in output directory.
    for (const badName of ['WebView2Loader.dll', 'deno.exe', 'yt-dlp.exe']) {
      const badFile = path.join(work, badName);
      await fs.writeFile(badFile, 'forbidden');
      const rejectArg = spawnSync(
        bash,
        [
          shellPath(scriptPath),
          '--exe',
          shellPath(badFile),
          '--libmpv',
          shellPath(mpvFile),
          '--libmpv-source',
          shellPath(srcFile),
          '--version',
          '2.0.0',
          '--out',
          shellPath(outDir),
        ],
        { encoding: 'utf8' }
      );
      assert.equal(rejectArg.status, 1, `Expected refusal for ${badName}`);
      assert.match(rejectArg.stderr, /Refusing forbidden/);

      const dirtyOut = path.join(work, `dirty_${badName}`);
      await fs.mkdir(dirtyOut, { recursive: true });
      await fs.writeFile(path.join(dirtyOut, badName), 'forbidden');
      const rejectDirty = spawnSync(
        bash,
        [
          shellPath(scriptPath),
          '--exe',
          shellPath(exeFile),
          '--libmpv',
          shellPath(mpvFile),
          '--libmpv-source',
          shellPath(srcFile),
          '--version',
          '2.0.0',
          '--out',
          shellPath(dirtyOut),
        ],
        { encoding: 'utf8' }
      );
      assert.equal(rejectDirty.status, 1, `Expected refusal for dirty out dir with ${badName}`);
      assert.match(rejectDirty.stderr, /Refusing directory containing forbidden/);
    }

    // Builds SeaowMusic_2.0.0_x64-setup.exe when makensis is available.
    const probeMakensis = spawnSync('makensis', ['-VERSION'], { encoding: 'utf8' });
    if (probeMakensis.status === 0) {
      const buildRes = spawnSync(
        bash,
        [
          shellPath(scriptPath),
          '--exe',
          shellPath(exeFile),
          '--libmpv',
          shellPath(mpvFile),
          '--libmpv-source',
          shellPath(srcFile),
          '--version',
          '2.0.0',
          '--out',
          shellPath(outDir),
        ],
        { encoding: 'utf8', timeout: 30_000 }
      );
      assert.equal(buildRes.status, 0, `${buildRes.stderr}\n${buildRes.stdout}`);
      const setupPath = path.join(outDir, 'SeaowMusic_2.0.0_x64-setup.exe');
      const stat = await fs.stat(setupPath);
      assert.ok(stat.size > 0, 'Expected non-empty NSIS installer binary');
    }
  } finally {
    await fs.rm(work, { recursive: true, force: true });
  }
});

