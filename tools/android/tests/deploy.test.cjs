const test = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const repoRoot = path.resolve(__dirname, '../../..');

test('Android OTA publication safeguards (isolated PowerShell fixtures)', { skip: process.platform !== 'win32' }, () => {
  // A PowerShell 7 host can export its module paths to Node; Windows PowerShell must load its own modules.
  const env = { ...process.env };
  for (const key of Object.keys(env)) {
    if (key.toLowerCase() === 'psmodulepath') delete env[key];
  }
  const result = spawnSync('powershell.exe', [
    '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
    '-File', path.join(__dirname, 'deploy.test.ps1'),
  ], { encoding: 'utf8', env });
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
  process.stdout.write(result.stdout);
});

test('deploy_android.mjs validates APK paths, R2 keys, aapt2 metadata, manifest schema and public SHA-256', async () => {
  const deployAndroid = await import('../deploy_android.mjs');

  // 1. APK path resolution & -unsigned refusal
  assert.equal(
    deployAndroid.resolveAndroidApkPath({ repoRoot, distribution: 'direct' }),
    path.join(repoRoot, 'apps/android/out/direct/SeaowMusic_latest_arm64.apk')
  );
  assert.equal(
    deployAndroid.resolveAndroidApkPath({ repoRoot, distribution: 'store' }),
    path.join(repoRoot, 'apps/android/out/store/SeaowMusic_latest_arm64.apk')
  );
  assert.throws(
    () => deployAndroid.resolveAndroidApkPath({ repoRoot, apkPath: '/tmp/SeaowMusic_1.0.3_arm64-unsigned.apk' }),
    /unsigned APK/i
  );
  assert.throws(
    () => deployAndroid.resolveAndroidApkPath({ repoRoot, distribution: 'invalid' }),
    /Invalid distribution/i
  );

  // 2. Safe R2 key validation
  deployAndroid.assertSafeAndroidR2Key('updates/android/latest.json');
  deployAndroid.assertSafeAndroidR2Key('updates/android/SeaowMusic_latest_arm64.apk');
  deployAndroid.assertSafeAndroidR2Key('updates/android/1.0.3/SeaowMusic_arm64-0123456789ab.apk');
  for (const badKey of [
    'updates/release/latest.json',
    'updates/android/../release/latest.json',
    'updates\\android\\latest.json',
    'updates/android//latest.json',
    'updates/android/%2e%2e/latest.json',
    'updates/android/1.0.3/not-an-apk.txt'
  ]) {
    assert.throws(() => deployAndroid.assertSafeAndroidR2Key(badKey), /outside|Unsafe/i, `accepted ${badKey}`);
  }

  // 3. aapt2 badging parsing
  const parsed = deployAndroid.parseAapt2Badging(
    "package: name='com.seaow.music' versionCode='1000003' versionName='1.0.3' compileSdkVersion='36'\napplication-label:'Seaow Music'"
  );
  assert.deepEqual(parsed, { packageName: 'com.seaow.music', versionName: '1.0.3', versionCode: 1000003 });
  assert.throws(
    () => deployAndroid.parseAapt2Badging("package: name='other.app' versionCode='1000003' versionName='1.0.3'"),
    /com\.seaow\.music/
  );
  assert.throws(
    () => deployAndroid.parseAapt2Badging("package: name='com.seaow.music' versionCode='1000003' versionName='../1.0.3'"),
    /Invalid Android release versionName/
  );

  // 4. Manifest schema matches deploy_android.ps1 & mobile/update.rs (accepts both cdn.seaow.com & music.seaow.com)
  const sha = 'a'.repeat(64);
  const url = 'https://cdn.seaow.com/updates/android/1.0.3/SeaowMusic_arm64-aaaaaaaaaaaa.apk';
  const legacyUrl = 'https://music.seaow.com/updates/android/1.0.3/SeaowMusic_arm64-aaaaaaaaaaaa.apk';
  const manifest = deployAndroid.buildAndroidManifest({
    version: '1.0.3',
    notes: 'Correctifs lecture mobile',
    pubDate: '2026-12-07T20:00:00Z',
    downloadUrl: url,
    sha256: sha.toUpperCase(),
    size: 123456
  });
  assert.equal(deployAndroid.buildAndroidManifest({
    version: '1.0.3',
    notes: 'Legacy alias',
    pubDate: '2026-12-07T20:00:00Z',
    downloadUrl: legacyUrl,
    sha256: sha,
    size: 123456
  }).url, legacyUrl);
  assert.deepEqual(manifest, {
    version: '1.0.3',
    notes: 'Correctifs lecture mobile',
    pub_date: '2026-12-07T20:00:00Z',
    url,
    sha256: sha,
    size: 123456,
    platforms: {
      'android-arm64': { url, sha256: sha, size: 123456 },
      'android-aarch64': { url, sha256: sha, size: 123456 }
    }
  });

  // 5. CLI arg parsing
  assert.deepEqual(deployAndroid.parseArgs(['--distribution', 'direct', '--notes', 'Test', '--manifest-only']), {
    channel: 'release',
    distribution: 'direct',
    notes: 'Test',
    manifestOnly: true
  });
  assert.equal(deployAndroid.parseArgs(['--channel', 'beta']).channel, 'beta');
  assert.equal(deployAndroid.parseArgs(['--channel=nightly']).channel, 'nightly');
  assert.throws(() => deployAndroid.parseArgs(['--channel', 'alpha']), /Invalid --channel/);
  assert.throws(() => deployAndroid.parseArgs(['--unknown']), /Unknown option/);
  deployAndroid.assertSafeAndroidR2Key('updates/android/beta/latest.json', 'beta');
  deployAndroid.assertSafeAndroidR2Key('updates/android/nightly/2.5.0/SeaowMusic_arm64-abc.apk', 'nightly');
  assert.equal(
    deployAndroid.parseAapt2Badging("package: name='com.seaow.music.beta' versionCode='2050000' versionName='2.5.0'\n", 'beta').packageName,
    'com.seaow.music.beta'
  );
  assert.equal(
    deployAndroid.parseAapt2Badging("package: name='com.seaow.music.nightly' versionCode='2050000' versionName='2.5.0'\n", 'nightly').packageName,
    'com.seaow.music.nightly'
  );

  // 6. Public bytes & SHA-256 verification
  const payload = Buffer.from('signed-apk-payload');
  const payloadSha = crypto.createHash('sha256').update(payload).digest('hex');
  await deployAndroid.verifyPublicBytes(
    url,
    payloadSha,
    payload.length,
    async () => new Response(payload, { status: 200 })
  );
  await assert.rejects(
    () => deployAndroid.verifyPublicBytes(url, 'b'.repeat(64), payload.length, async () => new Response(payload, { status: 200 })),
    /SHA-256 mismatch/
  );
  await assert.rejects(
    () => deployAndroid.verifyPublicBytes(url, payloadSha, payload.length + 5, async () => new Response(payload, { status: 200 })),
    /size mismatch/
  );
  await assert.rejects(
    () => deployAndroid.verifyPublicBytes('http://music.seaow.com/updates/android/app.apk', payloadSha, payload.length, async () => new Response(payload)),
    /Unsafe Android public verification URL/
  );
});

test('deploy_updates.mjs validates R2 keys, preserves same-version platforms on merge, and validates signatures', async () => {
  const deployUpdates = await import('../../desktop/deploy_updates.mjs');

  // 1. Safe R2 keys (updates/<channel>/latest.json, never latest-<channel>.json)
  deployUpdates.assertSafeDesktopR2Key('updates/release/latest.json', 'release');
  deployUpdates.assertSafeDesktopR2Key('updates/release/1.0.2/seaow-music-windows-x64.exe', 'release');
  deployUpdates.assertSafeDesktopR2Key('updates/beta/latest.json', 'beta');
  deployUpdates.assertSafeDesktopR2Key('updates/nightly/2.5.0/seaow-music-linux-x86_64', 'nightly');
  deployUpdates.assertSafeDesktopR2Key('updates/ptb/1.0.2/seaow-music-linux-x86_64', 'ptb');
  for (const [badKey, channel] of [
    ['updates/release/latest-release.json', 'release'],
    ['updates/ptb/latest.json', 'release'],
    ['updates/release/../ptb/latest.json', 'release'],
    ['updates\\release\\latest.json', 'release'],
    ['updates/release//latest.json', 'release']
  ]) {
    assert.throws(() => deployUpdates.assertSafeDesktopR2Key(badKey, channel), /outside|Unsafe|legacy/i);
  }

  // 2. CLI arg parsing
  assert.deepEqual(deployUpdates.parseArgs(['--channel', 'release', '--linux-only']), {
    channel: 'release',
    notes: 'Mise à jour de maintenance et améliorations de performance.',
    windowsOnly: false,
    linuxOnly: true,
    replacePlatforms: false,
    manifestOnly: false
  });
  assert.throws(() => deployUpdates.parseArgs(['--windows-only', '--linux-only']), /Cannot specify both/);
  assert.equal(deployUpdates.parseArgs(['--channel', 'beta']).channel, 'beta');
  assert.equal(deployUpdates.parseArgs(['--channel', 'nightly']).channel, 'nightly');
  assert.throws(() => deployUpdates.parseArgs(['--channel', 'alpha']), /Invalid channel/);

  // 3. Same-version platforms merge (single-OS deploy must never clobber the other OS)
  const existingSameVersion = {
    version: '1.0.2',
    notes: 'Old notes',
    pub_date: '2026-12-07T18:00:00Z',
    platforms: {
      'windows-x86_64': {
        signature: 'win-sig-existing',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-windows-x64.exe'
      },
      'linux-x86_64': {
        signature: 'linux-sig-old',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-linux-x86_64'
      }
    }
  };
  const mergedLinuxOnly = deployUpdates.mergeDesktopManifest({
    existingManifest: existingSameVersion,
    version: '1.0.2',
    notes: 'Linux update',
    pubDate: '2026-12-07T20:00:00Z',
    newPlatforms: {
      'linux-x86_64': {
        signature: 'linux-sig-new',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-linux-x86_64'
      }
    }
  });
  assert.deepEqual(mergedLinuxOnly, {
    version: '1.0.2',
    notes: 'Linux update',
    pub_date: '2026-12-07T20:00:00Z',
    platforms: {
      'windows-x86_64': {
        signature: 'win-sig-existing',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-windows-x64.exe'
      },
      'linux-x86_64': {
        signature: 'linux-sig-new',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-linux-x86_64'
      }
    }
  });

  // 4. --replace-platforms clears existing platforms for the same version
  const replaced = deployUpdates.mergeDesktopManifest({
    existingManifest: existingSameVersion,
    version: '1.0.2',
    notes: 'Replace only Linux',
    pubDate: '2026-12-07T20:00:00Z',
    newPlatforms: {
      'linux-x86_64': {
        signature: 'linux-sig-new',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-linux-x86_64'
      }
    },
    replacePlatforms: true
  });
  assert.deepEqual(Object.keys(replaced.platforms), ['linux-x86_64']);

  // 5. Version bump (1.0.1 -> 1.0.2) must NOT carry over stale 1.0.1 platform URLs
  const bumped = deployUpdates.mergeDesktopManifest({
    existingManifest: {
      version: '1.0.1',
      platforms: {
        'windows-x86_64': {
          signature: 'win-101',
          url: 'https://music.seaow.com/updates/release/1.0.1/seaow-music-windows-x64.exe'
        }
      }
    },
    version: '1.0.2',
    notes: 'v1.0.2',
    pubDate: '2026-12-07T20:00:00Z',
    newPlatforms: {
      'linux-x86_64': {
        signature: 'linux-102',
        url: 'https://music.seaow.com/updates/release/1.0.2/seaow-music-linux-x86_64'
      }
    }
  });
  assert.deepEqual(Object.keys(bumped.platforms), ['linux-x86_64']);

  // 6. fetchExistingDesktopManifest handles 404 vs 500 fail-closed
  assert.equal(await deployUpdates.fetchExistingDesktopManifest('release', async () => new Response('Not Found', { status: 404 })), null);
  await assert.rejects(
    () => deployUpdates.fetchExistingDesktopManifest('release', async () => new Response('Server Error', { status: 500 })),
    /500/
  );

  // 7. Artifact & signature freshness validation
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'seaow-desktop-art-'));
  try {
    const winDir = path.join(tmpDir, 'win');
    const linuxDir = path.join(tmpDir, 'linux');
    fs.mkdirSync(winDir);
    fs.mkdirSync(linuxDir);

    const exe = path.join(winDir, 'seaow-music.exe');
    const exeSig = `${exe}.sig`;
    const setup = path.join(winDir, 'SeaowMusic_1.0.2_x64-setup.exe');
    const setupSig = `${setup}.sig`;
    fs.writeFileSync(exe, 'exe');
    fs.writeFileSync(exeSig, 'sig-win-exe\n');
    fs.writeFileSync(setup, 'setup');
    fs.writeFileSync(setupSig, 'sig-win-setup\n');
    const future = new Date(Date.now() + 2000);
    fs.utimesSync(exeSig, future, future);
    fs.utimesSync(setupSig, future, future);

    const winArtifacts = deployUpdates.resolveWindowsArtifacts({
      channel: 'release',
      version: '1.0.2',
      windowsDir: winDir,
      required: true
    });
    assert.equal(winArtifacts.exeSignature, 'sig-win-exe');

    const linBin = path.join(linuxDir, 'seaow-music-linux-x86_64');
    const linSig = `${linBin}.sig`;
    fs.writeFileSync(linBin, 'elf');
    fs.writeFileSync(linSig, 'sig-linux-bin\n');
    fs.utimesSync(linSig, future, future);
    fs.writeFileSync(path.join(linuxDir, 'SeaowMusic_latest_x86_64.deb'), 'deb');

    const linArtifacts = deployUpdates.resolveLinuxArtifacts({
      channel: 'release',
      linuxDir,
      required: true
    });
    assert.equal(linArtifacts.binSignature, 'sig-linux-bin');
    assert.deepEqual(linArtifacts.installers.map((i) => i.name), ['SeaowMusic_latest_x86_64.deb']);

    // Stale signature (older than binary) must fail closed
    const past = new Date(Date.now() - 10_000);
    fs.utimesSync(linSig, past, past);
    assert.throws(
      () => deployUpdates.resolveLinuxArtifacts({ channel: 'release', linuxDir, required: true }),
      /older than artifact/
    );
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
