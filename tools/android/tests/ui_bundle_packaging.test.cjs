const test = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const path = require('node:path');

for (const host of ['powershell.exe', 'pwsh.exe']) test(`Android UI bundle safeguards and real child environment (${host})`, { skip: process.platform !== 'win32' }, (context) => {
  const env = { ...process.env };
  for (const key of Object.keys(env)) if (key.toLowerCase() === 'psmodulepath') delete env[key];
  const result = spawnSync(host, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
    '-File', path.join(__dirname, 'ui_bundle_packaging.test.ps1')], { encoding: 'utf8', env, timeout: 120_000 });
  if (result.error?.code === 'ENOENT') { context.skip(`${host} is unavailable`); return; }
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
  process.stdout.write(result.stdout);
});
