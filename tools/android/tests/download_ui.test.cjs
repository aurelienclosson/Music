const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createRequire } = require('node:module');
const { test } = require('node:test');

const root = path.resolve(__dirname, '../../..');
const requireUi = createRequire(path.join(root, 'apps/desktop/web/package.json'));
const ts = requireUi('typescript');
const { compile, parse } = requireUi('svelte/compiler');
const { render } = requireUi('svelte/server');
const file = 'apps/desktop/web/src/lib/components/shared/player/NowPlaying.svelte';
const landscapeFile = 'apps/desktop/web/src/lib/components/shared/player/NowPlayingMobileLandscape.svelte';
const portraitFile = 'apps/desktop/web/src/lib/components/shared/player/NowPlayingMobilePortrait.svelte';
const read = (file) => fs.readFileSync(path.join(root, file), 'utf8');
const source = read(file);
const landscapeSource = read(landscapeFile);
const portraitSource = read(portraitFile);
const controls = [];
for (const layoutSource of [landscapeSource, portraitSource]) {
  const tree = parse(layoutSource, { modern: true });
  function visit(node) {
    if (!node || typeof node !== 'object') return;
    if (node.type === 'RegularElement' && node.name === 'button' && layoutSource.slice(node.start, node.end).includes('data-mobile-np-download') && layoutSource.slice(node.start, node.end).includes('offline.toggleTrack(cur)')) controls.push(layoutSource.slice(node.start, node.end));
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) value.forEach(visit);
      else if (value && typeof value === 'object') visit(value);
    }
  }
  visit(tree.fragment);
}
assert.equal(controls.length, 2, 'portrait and landscape download controls must both be exercised');

const script = source.match(/<script lang="ts">([\s\S]*?)<\/script>/)[1];
const scriptAst = ts.createSourceFile(file, script, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const names = new Set(['cur', 'curDownloaded', 'curDownloading', 'curDownload', 'curDownloadLabel', 'curDownloadAction', 'curDownloadButtonLabel']);
const declarations = scriptAst.statements.filter((node) => ts.isVariableStatement(node) && node.declarationList.declarations.some((declaration) => names.has(declaration.name.getText(scriptAst)))).map((node) => node.getText(scriptAst)).join('\n');

function component(text, dependencies = {}) {
  const output = { exports: {} };
  const code = compile(text, { filename: file, generate: 'server' }).js.code;
  const compiled = ts.transpileModule(code, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS } }).outputText;
  vm.runInNewContext(compiled, { exports: output.exports, require: (name) => dependencies[name] ?? requireUi(name) });
  return output.exports.default;
}
const iconButton = component(read('apps/desktop/web/src/lib/components/shared/ui/IconButton.svelte'));
const ring = component(read('apps/desktop/web/src/lib/components/shared/ui/ProgressRing.svelte'));
const dictionary = {
  'offline.download': 'Download', 'offline.downloaded': 'Downloaded', 'offline.remove': 'Remove download',
  'offline.queued': 'Queued', 'offline.trackProgress': 'Downloading: {percent} %', 'offline.cancelDownload': 'Cancel download'
};

function rendered(markup, state, { android = true, legacyDownloaded = state.state === 'downloaded', legacyDownloading = ['queued', 'downloading'].includes(state.state) } = {}) {
  const buttons = [], rings = [], icons = [], actions = [];
  const dependencies = {
    'test:button': { __esModule: true, default: (renderer, props) => { buttons.push(props); iconButton(renderer, props); } },
    'test:ring': { __esModule: true, default: (renderer, props) => { rings.push(props); ring(renderer, props); } },
    'test:status': { __esModule: true, default: (_renderer, props) => { icons.push(props.kind); } }
  };
  const fixture = component(`<script lang="ts">
    import IconButton from 'test:button';
    import ProgressRing from 'test:ring';
    import MobileStatusIcon from 'test:status';
    let { player, offline, isAndroid, t } = $props();
    ${declarations}
  </script>${markup}`, dependencies);
  const track = { id: 'current', title: 'A long current song title' };
  const html = render(fixture, { props: {
    player: { current: track }, isAndroid: android,
    offline: {
      isTrackDownloaded: () => legacyDownloaded,
      isTrackDownloading: () => legacyDownloading,
      trackDownloadState(id) { assert.equal(android, true, 'Desktop must not consult the new Android presentation state'); assert.equal(id, track.id); return state; },
      toggleTrack(value) { actions.push(value); }
    },
    t: (key, params = {}) => (dictionary[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => params[name])
  } }).body;
  const labelMatch = html.match(/aria-label="([^"]*)"/);
  return { html, buttons, rings, icons, actions, track, ariaLabel: labelMatch ? labelMatch[1] : '' };
}

test('the complete shared player still compiles without warnings', () => {
  for (const [src, name] of [[source, file], [landscapeSource, landscapeFile], [portraitSource, portraitFile]]) {
    assert.deepEqual(compile(src, { filename: name, generate: 'client' }).warnings, []);
  }
});

test('portrait player title stays clean without redundant red CircleCheck status beside title', () => {
  const combined = `${source}\n${landscapeSource}\n${portraitSource}`;
  assert.equal(/data-mobile-download-title/.test(combined), false, 'Redundant title download check must remain removed');
  assert.equal(/\bCircleCheck\b/.test(combined), false, 'Legacy CircleCheck icon must remain removed from NowPlaying');
});

for (const [index, layout] of ['landscape', 'portrait'].entries()) {
  test(`${layout}: idle Android action starts the same track and uses one clear label`, () => {
    const value = rendered(controls[index], { state: 'none', percent: 0 });
    assert.deepEqual(value.icons, ['download-idle']);
    assert.equal(value.rings.length, 0);
    assert.equal(value.ariaLabel, 'Download');
    assert.match(controls[index], /onclick=\{\(\) => void offline\.toggleTrack\(cur\)\}/);
  });

  test(`${layout}: queued Android download has a static waiting clock and a cancel action`, () => {
    const value = rendered(controls[index], { state: 'queued', percent: 0 });
    assert.equal(value.rings[0].queued, true);
    assert.match(value.html, /M12 7v5l3 2/);
    assert.ok(!value.html.includes('animate-spin'));
    assert.equal(value.ariaLabel, 'Cancel download · Queued');
    assert.deepEqual(value.icons, []);
  });

  test(`${layout}: measured progress, including 100%, never claims durable completion`, () => {
    for (const percent of [0, 37, 100]) {
      const value = rendered(controls[index], { state: 'downloading', percent });
      assert.equal(value.rings[0].percent, percent);
      assert.equal(value.rings[0].queued, false);
      assert.deepEqual(value.icons, []);
      assert.equal(value.ariaLabel, `Cancel download · Downloading: ${percent} %`);
      assert.match(value.html, new RegExp(`stroke-dasharray="${percent} 100"`));
    }
  });

  test(`${layout}: durable file wins over a still-present legacy queue flag`, () => {
    const value = rendered(controls[index], { state: 'downloaded', percent: 100 }, { legacyDownloading: true });
    assert.deepEqual(value.icons, ['download-done']);
    assert.equal(value.rings.length, 0);
    assert.equal(value.ariaLabel, 'Remove download · Downloaded');
  });

  test(`${layout}: non-Android retains spinner, download-done completion icon and action labels`, () => {
    const active = rendered(controls[index], { state: 'downloading', percent: 43 }, { android: false });
    assert.match(active.html, /animate-spin/);
    assert.equal(active.rings.length, 0);
    assert.equal(active.ariaLabel, 'Download');
    const done = rendered(controls[index], { state: 'downloaded', percent: 100 }, { android: false });
    assert.deepEqual(done.icons, ['download-done']);
    assert.equal(done.ariaLabel, 'Remove download');
  });
}
