// Run the real Linux packaging script against a disposable checkout and fake external commands.
// No dependency installation, download, native build or signing is performed.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

const repository = fileURLToPath(new URL('../../../../', import.meta.url));
const bash = process.env.TEST_BASH ?? (process.platform === 'win32' ? 'C:/Program Files/Git/bin/bash.exe' : 'bash');
const shellPath = (value) => process.platform === 'win32'
  ? value.replace(/^([A-Za-z]):/, (_match, drive) => `/${drive.toLowerCase()}`).replaceAll('\\', '/')
  : value;
const expected = { 'playback/yt-dlp': 'yt-dlp', 'playback/deno': 'deno' };
const copied = ['tools/desktop/build_linux.sh', 'apps/desktop/shell/tauri.conf.json', 'apps/desktop/shell/tauri.linux.conf.json', 'apps/desktop/shell/tauri.ptb.conf.json', 'apps/desktop/shell/tauri.canary.conf.json'];

async function fixture() {
  const temporaryRoot = await fs.realpath(os.tmpdir());
  const root = await fs.mkdtemp(path.join(temporaryRoot, 'seaow-linux-packaging-'));
  const scriptTemporary = path.join(root, 'script-temporary');
  if (!path.resolve(scriptTemporary).startsWith(root + path.sep)) throw new Error('Invalid script temporary directory.');
  await fs.mkdir(scriptTemporary);
  const write = async (relative, content) => {
    const file = path.join(root, relative);
    await fs.mkdir(path.dirname(file), { recursive: true });
    await fs.writeFile(file, content, { mode: 0o755 });
  };
  for (const file of copied) await write(file, await fs.readFile(path.join(repository, file)));
  const fixtureVersion = JSON.parse(await fs.readFile(path.join(root, 'apps/desktop/shell/tauri.conf.json'), 'utf8')).version;
  assert.equal(typeof fixtureVersion, 'string');
  assert.notEqual(fixtureVersion, '');
  // A platform file that must never be read on the Linux configuration path.
  await write('apps/desktop/shell/tauri.windows.conf.json', 'INVALID WINDOWS CONFIG: Linux must not load this');
  await write('apps/desktop/shell/playback/yt-dlp', 'existing Linux yt-dlp fixture');
  await write('apps/desktop/shell/playback/deno', 'existing Linux deno fixture');
  await write('apps/desktop/shell/playback/yt-dlp.exe', 'Windows file that must remain excluded');
  await write('apps/desktop/shell/playback/libmpv-2.dll', 'Windows file that must remain excluded');
  await write('stubs/uname', '#!/usr/bin/env bash\n[[ "$1" == -s ]] && echo Linux || echo x86_64\n');
  await write('stubs/mktemp', '#!/usr/bin/env bash\nprintf "%s\\n" "$TEST_BUILD_TEMP"\n');
  await write('stubs/pnpm', '#!/usr/bin/env bash\nprintf "pnpm %s\\n" "$*" >> "$TEST_COMMANDS"\n');
  await write('stubs/chmod', '#!/usr/bin/env bash\nprintf "chmod %s\\n" "$*" >> "$TEST_COMMANDS"\n/usr/bin/chmod "$@"\n');
  for (const command of ['curl', 'wget', 'sudo', 'apt-get', 'dnf', 'pacman']) {
    await write(`stubs/${command}`, `#!/usr/bin/env bash\necho "Forbidden external command: ${command}" >&2\nexit 97\n`);
  }
  await write('apps/desktop/web/node_modules/.bin/tauri', '#!/usr/bin/env bash\nexec node "$TEST_TAURI_HELPER" "$@"\n');
  await write('fake-tauri.mjs', `
import fs from 'node:fs'; import path from 'node:path'; import assert from 'node:assert/strict';
const root = process.env.TEST_ROOT; const args = process.argv.slice(2);
assert.equal(path.resolve(process.cwd()), path.resolve(root, 'apps/desktop/shell'));
assert.equal(args[0], 'build'); assert.equal(args.includes('--ci'), true);
assert.equal(args[args.indexOf('--bundles') + 1], 'deb,rpm,appimage');
assert.equal(args.filter((arg) => arg === '--config').length, 1);
const snapshot = args[args.indexOf('--config') + 1];
const config = JSON.parse(fs.readFileSync(snapshot, 'utf8'));
assert.deepEqual(config.bundle.resources, ${JSON.stringify(expected)});
assert.equal(config.bundle.createUpdaterArtifacts, false);
assert.equal(config.build.beforeBuildCommand.script, 'pnpm build');
assert.equal(path.resolve(config.build.beforeBuildCommand.cwd), path.resolve(root, 'apps/desktop/web'));
const channel = process.env.TEST_CHANNEL;
assert.equal(config.version, ${JSON.stringify(fixtureVersion)});
assert.equal(config.productName, channel === 'release' ? 'Seaow Music' : 'Seaow Music ' + (channel === 'canary' ? 'Canary' : 'PTB'));
assert.equal(config.identifier, channel === 'release' ? 'com.seaow.music' : 'com.seaow.music.' + channel);
const binary = channel === 'release' ? 'seaow-music' : 'seaow-music-' + channel;
if (channel !== 'release') assert.equal(config.mainBinaryName, binary);
// Simulate another session changing source configuration after this snapshot was created.
fs.writeFileSync(path.join(root, 'apps', 'desktop', 'shell', 'tauri.conf.json'), JSON.stringify({version:config.version === '99.0.0' ? '98.0.0' : '99.0.0'}));
assert.equal(JSON.parse(fs.readFileSync(snapshot, 'utf8')).version, ${JSON.stringify(fixtureVersion)});
for (const [format, extension] of [['deb','deb'],['rpm','rpm'],['appimage','AppImage']]) {
 const directory = path.join(root,'target','release','bundle',format); fs.mkdirSync(directory,{recursive:true});
 const file = path.join(directory,'fixture.'+extension); fs.writeFileSync(file, channel+' '+format);
 // Strictly later than build-start even on coarse filesystem clocks.
 const later = new Date(Date.now()+2000); fs.utimesSync(file,later,later);
}
fs.writeFileSync(path.join(root,'target','release',binary), channel+' standalone');
fs.writeFileSync(path.join(root,'tauri-observed.json'), JSON.stringify({args,snapshot,config}));
`);
  const run = (channel = 'ptb') => spawnSync(bash, ['--noprofile', '--norc', '-c',
    'export PATH="$TEST_STUBS:$PATH"; /usr/bin/chmod +x "$TEST_STUBS"/* "$TEST_TAURI"; exec bash "$TEST_SCRIPT" "$TEST_CHANNEL"'
  ], {
    cwd: root, encoding: 'utf8', timeout: 30_000,
    env: { ...process.env, INSTALL_DEPS: '0', TEST_CHANNEL: channel, TEST_ROOT: root,
      TEST_STUBS: shellPath(path.join(root, 'stubs')), TEST_TAURI: shellPath(path.join(root, 'apps/desktop/web/node_modules/.bin/tauri')),
      TEST_SCRIPT: shellPath(path.join(root, 'tools/desktop/build_linux.sh')),
      TEST_BUILD_TEMP: shellPath(scriptTemporary),
      TEST_TAURI_HELPER: shellPath(path.join(root, 'fake-tauri.mjs')),
      TEST_COMMANDS: shellPath(path.join(root, 'commands.log')),
      TAURI_SIGNING_PRIVATE_KEY_PATH: path.join(root, 'nonexistent-signing-key')
    }
  });
  const cleanup = async () => {
    const resolved = await fs.realpath(root);
    if (!resolved.startsWith(temporaryRoot + path.sep) || !path.basename(resolved).startsWith('seaow-linux-packaging-')) {
      throw new Error('Refusing to remove a fixture outside its intended temporary directory.');
    }
    await fs.rm(resolved, { recursive: true, force: true });
  };
  return { root, version: fixtureVersion, run, cleanup };
}

for (const channel of ['ptb', 'canary', 'release']) test(`Linux ${channel} uses an immutable Linux-only resource configuration`, async () => {
  const app = await fixture();
  try {
    const result = app.run(channel);
    assert.equal(result.status, 0, result.stderr + '\n' + result.stdout);
    const observed = JSON.parse(await fs.readFile(path.join(app.root, 'tauri-observed.json'), 'utf8'));
    assert.deepEqual(observed.config.bundle.resources, expected);
    assert.equal(observed.config.version, app.version);
    assert.equal(observed.snapshot.includes('desktop-linux-' + channel + '-' + app.version + '-'), true);
    const output = path.join(app.root, 'apps/desktop/assets/linux/out', channel);
    for (const extension of ['deb', 'rpm', 'AppImage']) {
      assert.equal(await fs.readFile(path.join(output, `SeaowMusic_latest_x86_64.${extension}`), 'utf8'), channel + ' ' + extension.toLowerCase());
    }
    assert.equal(await fs.readFile(path.join(output, 'seaow-music-linux-x86_64'), 'utf8'), channel + ' standalone');
    const commands = await fs.readFile(path.join(app.root, 'commands.log'), 'utf8');
    assert.match(commands, /chmod 0755 .*playback\/yt-dlp .*playback\/deno/);
    // The executable bits are enforced even for dependencies already present before the script starts.
    assert.match(commands, /pnpm --dir .*\/apps\/desktop\/web install --frozen-lockfile/);
  } finally { await app.cleanup(); }
});

test('an unexpected inherited resource aborts Linux packaging before any build command', async () => {
  const app = await fixture();
  try {
    const base = path.join(app.root, 'apps/desktop/shell/tauri.conf.json');
    const config = JSON.parse(await fs.readFile(base, 'utf8'));
    config.bundle.resources['playback/forgotten.exe'] = 'forgotten.exe';
    await fs.writeFile(base, JSON.stringify(config));
    const result = app.run();
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /Linux resources must contain only/);
    await assert.rejects(fs.access(path.join(app.root, 'tauri-observed.json')), { code: 'ENOENT' });
  } finally { await app.cleanup(); }
});
