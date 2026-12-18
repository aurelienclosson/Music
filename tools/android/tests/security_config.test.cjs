const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const root = path.resolve(__dirname, '../../..');
const read = file => fs.readFileSync(path.join(root, 'apps/android/app/src', file), 'utf8').replace(/<!--[\s\S]*?-->/g, '');

test('Android denies external cleartext while preserving exact app/IPC/loopback hosts', () => {
  const manifest = read('main/AndroidManifest.xml');
  assert.match(manifest, /android:usesCleartextTraffic="false"/);
  assert.match(manifest, /android:networkSecurityConfig="@xml\/network_security_config"/);
  const xml = read('main/res/xml/network_security_config.xml');
  assert.match(xml, /<base-config\s+cleartextTrafficPermitted="false"\s*\/>/);
  assert.equal([...xml.matchAll(/<domain-config\b/g)].length, 1);
  const hosts = [...xml.matchAll(/<domain\s+includeSubdomains="false">([^<]+)<\/domain>/g)].map(match => match[1]);
  assert.deepEqual(hosts.sort(), ['127.0.0.1', 'ipc.localhost', 'tauri.localhost']);
  assert.equal([...xml.matchAll(/<domain(?=\s|>)/g)].length, hosts.length, 'no domain can silently omit its subdomain restriction');
  assert.equal([...xml.matchAll(/cleartextTrafficPermitted="true"/g)].length, 1);
  assert.doesNotMatch(xml, /includeSubdomains="true"|<debug-overrides|<trust-anchors/);
});

test('FileProvider grants only Seaow/Music capture Pictures instead of broad private/cache/external files', () => {
  const xml = read('main/res/xml/file_paths.xml');
  assert.match(xml, /<external-files-path\s+name="capture_pictures"\s+path="Seaow\/Music\/Pictures\/"\s*\/>/);
  assert.equal([...xml.matchAll(/<[\w-]+-path\b/g)].length, 1);
  assert.doesNotMatch(xml, /<external-path\b|<cache-path\b|<files-path\b|path="\.\/?"/);
  const manifest = read('main/AndroidManifest.xml');
  const provider = manifest.match(/<provider\b[\s\S]*?<\/provider>/)?.[0];
  assert.ok(provider, 'retain the provider used by Wry HTML capture');
  assert.match(provider, /android:authorities="\$\{applicationId\}\.fileprovider"/);
  assert.match(provider, /android:exported="false"/);
  assert.match(provider, /android:grantUriPermissions="true"/);
});

test('Android backup exclusions, store-compliant manifest permissions, and launcher label are enforced', () => {
  const manifest = read('main/AndroidManifest.xml');
  const storeFlavor = read('store/AndroidManifest.xml');
  const directFlavor = read('direct/AndroidManifest.xml');
  const strings = read('main/res/values/strings.xml');

  assert.match(manifest, /android:allowBackup="false"/);
  assert.match(manifest, /android:fullBackupContent="false"/);
  assert.match(manifest, /android:dataExtractionRules="@xml\/data_extraction_rules"/);
  // Base and store manifests NEVER declare sideload permissions (Samsung Galaxy Store / Google Play / Auto Blocker compliant)
  assert.doesNotMatch(manifest, /android\.permission\.REQUEST_INSTALL_PACKAGES/);
  assert.doesNotMatch(manifest, /android\.permission\.UPDATE_PACKAGES_WITHOUT_USER_ACTION/);
  assert.match(storeFlavor, /android\.permission\.REQUEST_INSTALL_PACKAGES"[^>]*tools:node="remove"/);
  assert.match(storeFlavor, /android:value="store"/);
  // Direct self-hosted flavor explicitly opts into sideload permissions
  assert.match(directFlavor, /android\.permission\.REQUEST_INSTALL_PACKAGES/);
  assert.match(directFlavor, /android:value="direct"/);
  assert.doesNotMatch(manifest, /android\.permission\.(?:MANAGE_EXTERNAL_STORAGE|READ_EXTERNAL_STORAGE|WRITE_EXTERNAL_STORAGE|QUERY_ALL_PACKAGES)/);

  // Internal app name is "Seaow Music" while launcher icon label is "Music"
  assert.match(strings, /<string name="app_name">Seaow Music<\/string>/);
  assert.match(strings, /<string name="launcher_name">Music<\/string>/);
  assert.match(manifest, /android:label="@string\/app_name"/);
  assert.match(manifest, /android:label="@string\/launcher_name"/);
});
