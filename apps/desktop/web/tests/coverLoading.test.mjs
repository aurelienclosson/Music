import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';

const source = await readFile(new URL('../src/lib/shared/catalog.ts', import.meta.url), 'utf8');
const compiled = ts.transpileModule(source, { compilerOptions: {
  target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS
} }).outputText;

function harness() {
  const images = [];
  let active = 0, maximum = 0;
  let decode = () => Promise.resolve();
  class Image {
    complete = false;
    naturalWidth = 0;
    naturalHeight = 0;
    set src(value) { this.url = value; images.push(this); active++; maximum = Math.max(maximum, active); }
    decode() { return decode(this); }
    load(width = 64, height = width) {
      active--; this.complete = true; this.naturalWidth = width; this.naturalHeight = height;
      this.onload?.();
    }
    fail() { active--; this.onerror?.(); }
  }
  const context = vm.createContext({ exports: {}, URL, Image,
    window: { devicePixelRatio: 1, matchMedia: () => ({ addEventListener() {} }) } });
  new vm.Script(compiled).runInContext(context);
  return { api: context.exports, images, maximum: () => maximum, decode: value => { decode = value; } };
}
const cover = 'https://lh3.googleusercontent.com/synthetic-cover=w544-h544-l90-rj';
const flush = async () => { await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); };

test('a page of speculative artwork stays bounded while all first-page images are eventually decoded', async () => {
  const h = harness();
  const items = Array.from({ length: 24 }, (_, i) => ({ cover: cover.replace('synthetic-cover', 'cover-' + i) }));
  h.api.preloadCovers(items, 220, 24);
  assert.equal(h.images.length, 6);
  for (let index = 0; index < h.images.length; index++) {
    assert.equal(h.images[index].fetchPriority, 'low');
    h.images[index].load(256);
    await flush();
  }
  assert.equal(h.images.length, 24);
  assert.equal(h.maximum(), 6);
  for (const item of items) assert.equal(h.api.isImageLoaded(h.api.coverSrc(item.cover, 220)), true);
});

test('repeated warm-ups deduplicate requests and an image failure remains retryable', async () => {
  const h = harness();
  h.api.preloadImage(cover);
  h.api.preloadImage(cover);
  assert.equal(h.images.length, 1);
  h.images[0].fail(); await flush();
  assert.equal(h.api.isImageLoaded(cover), false);
  h.api.preloadImage(cover);
  assert.equal(h.images.length, 2);
  h.images[1].load(); await flush();
  h.api.preloadImage(cover);
  assert.equal(h.images.length, 2);
});

test('artwork becomes reusable after its decode rather than before the pixels are ready', async () => {
  const h = harness();
  let ready;
  h.decode(() => new Promise(resolve => { ready = resolve; }));
  const url = h.api.coverSrc(cover, 56);
  h.api.preloadImage(url);
  h.images[0].load();
  assert.equal(h.api.isImageLoaded(url), false);
  ready(); await flush();
  assert.equal(h.api.isImageLoaded(url), true);
  assert.equal(h.api.loadedCoverSrc(cover, 220), url);
});

test('opening a card or hero can immediately reuse the loaded thumbnail of the same picture', async () => {
  const h = harness();
  const small = h.api.coverSrc(cover, 56);
  h.api.preloadImage(small); h.images[0].load(); await flush();
  assert.equal(h.api.loadedCoverSrc(cover, 220), small);
  assert.equal(h.api.loadedCoverSrc(cover, 544), small);
  const medium = h.api.coverSrc(cover, 220);
  const large = h.api.coverSrc(cover, 544);
  h.api.markImageLoaded(large); h.api.markImageLoaded(medium);
  assert.equal(h.api.loadedCoverSrc(cover, 220), medium);
  assert.equal(h.api.loadedCoverSrc(cover, 80), medium);
  assert.equal(h.api.loadedCoverSrc(cover, 800), large);
});

test('artwork identities preserve image options, account query tokens and custom/private URLs', () => {
  const h = harness();
  h.api.markImageLoaded(h.api.coverSrc(cover + '?token=first', 56));
  assert.equal(h.api.loadedCoverSrc(cover + '?token=second', 220), undefined);
  assert.equal(h.api.loadedCoverSrc(cover.replace('-l90-rj', '-c-rw') + '?token=first', 220), undefined);
  h.api.markImageLoaded('https://private.example/cover=w64-h64');
  assert.equal(h.api.loadedCoverSrc('https://private.example/cover=w256-h256', 220), undefined);
  h.api.markImageLoaded('https://lh3.googleusercontent.com.attacker.example/cover=w64-h64');
  assert.equal(h.api.loadedCoverSrc('https://lh3.googleusercontent.com.attacker.example/cover=w256-h256', 220), undefined);
});

test('local custom artwork is not changed or needlessly speculatively fetched', () => {
  const h = harness();
  for (const url of ['data:image/png;base64,QQ==', 'blob:local-unique', 'asset://localhost/cover.jpg', 'http://127.0.0.1:8134/cover/private-token/file']) {
    assert.equal(h.api.coverSrc(url, 544, 2), url);
  }
  h.api.preloadImage('data:image/png;base64,QQ==');
  h.api.preloadImage('blob:local-unique');
  assert.equal(h.images.length, 0);
});

test('a decoding rejection does not block subsequent images or discard usable downloaded pixels', async () => {
  const h = harness();
  h.decode(() => Promise.reject(new Error('not available')));
  h.api.preloadImage(cover); h.images[0].load(); await flush();
  assert.equal(h.api.isImageLoaded(cover), true);
  h.api.preloadImage(cover + '?next');
  assert.equal(h.images.length, 2);
});
