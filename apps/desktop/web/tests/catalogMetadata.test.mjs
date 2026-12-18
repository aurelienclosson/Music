// The observed Quick picks strings below are synthetic fixtures, not saved account responses.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/lib/shared/catalog.ts', import.meta.url), 'utf8');
const compiled = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
const { toTrack, toTile, fixComma } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`);
const entry = (values = {}) => ({ kind: 'track', id: 'syntheticBadNews', title: 'Bad News', ...values });

test('observed plain Quick picks credits exclude counts and repeated title without inventing artist IDs', () => {
  const track = toTrack(entry({ subtitle: 'Stellar, black gryph0n et baasik • 9 M lectures • Bad News' }));
  assert.equal(track.artist, 'Stellar, black gryph0n et baasik');
  assert.equal(track.title, 'Bad News');
  assert.equal(track.artistId, undefined);
  assert.equal(track.artists, undefined);
  assert.equal(track.duration, 0);
});

test('actual numeric artist names and complete structured collaboration credits are preserved', () => {
  for (const name of ['50 Cent', '2 Chainz', '100 gecs', '1K Phew', '311', '1991']) assert.equal(toTrack(entry({ subtitle: `${name} • 9 M views • Bad News` })).artist, name);
  const artists = [{ name: 'Stellar', id: 'UCfirst' }, { name: 'black gryph0n', id: 'UCsecond' }, { name: 'baasik', id: 'UCthird' }];
  const track = toTrack(entry({ artist: 'Stellar, black gryph0n et baasik', artists, artistId: 'UCfirst', duration: 187 }));
  assert.equal(track.artist, 'Stellar, black gryph0n et baasik');
  assert.deepEqual(track.artists, artists);
  assert.equal(track.duration, 187);
});

test('a count or clock duration in the credit position never becomes an artist', () => {
  for (const subtitle of [
    '9 M lectures • Bad News',
    '259 lectures • Bad News',
    '3:07 • Bad News',
    '1.8M plays',
    '25K plays',
    '<1K plays',
    '1 play',
    '1,8M de lectures',
    '1.5M monthly listeners'
  ]) assert.equal(toTrack(entry({ subtitle })).artist, '', subtitle);
  assert.equal(toTrack(entry({ subtitle: '9 M • Bad News' })).duration, 0);
});

test('possible first-segment credits survive numeric names and names matching the track or album', () => {
  for (const [artist, title, album] of [['1991', 'The Party', 'The Party'], ['The xx', 'Intro', 'The xx'], ['Black Sabbath', 'Black Sabbath', 'Black Sabbath'], ['Iron Maiden', 'Iron Maiden', 'Iron Maiden']]) {
    const track = toTrack(entry({ title, album, subtitle: `${artist} • 9 M lectures • ${album}` }));
    assert.equal(track.artist, artist);
    assert.equal(track.artistId, undefined);
  }
  assert.equal(toTrack(entry({ subtitle: '1991' })).artist, '1991');
  assert.equal(toTrack(entry({ kind: 'album', subtitle: '1991' })).artist, '');
  assert.equal(toTrack(entry({ kind: 'album', subtitle: '1991 • 9 M views' })).artist, '1991');
});

test('duration is taken from complete clock segments, not a count or digits in a name', () => {
  assert.equal(toTrack(entry({ subtitle: 'Stellar • 9 M lectures • Bad News • 3:07' })).duration, 187);
  assert.equal(toTrack(entry({ subtitle: 'Stellar • 1:02:03' })).duration, 3723);
  assert.equal(toTrack(entry({ subtitle: 'Stellar • 3:99' })).duration, 0);
  assert.equal(toTrack(entry({ subtitle: 'Stellar • 3:07', duration: 190 })).duration, 190);
});

test('podcast dates do not become creators and identified show credits remain intact', () => {
  const dated = toTrack(entry({ kind: 'episode', subtitle: 'Il y a 2 jours • 1 h 12 min', duration: 4320 }));
  assert.equal(dated.artist, '');
  assert.equal(dated.duration, 4320);
  const credited = toTrack(entry({ kind: 'episode', artist: 'Ondes Nocturnes', album: 'Ondes Nocturnes', albumId: 'MPSPsyntheticShow', duration: 4320 }));
  assert.equal(credited.artist, 'Ondes Nocturnes');
  assert.equal(credited.albumId, 'MPSPsyntheticShow');
  assert.equal(credited.artistId, undefined);
});

test('comma spacing leaves decimal and grouped counters unchanged', () => {
  assert.equal(fixComma('Stellar,black gryph0n et baasik'), 'Stellar, black gryph0n et baasik');
  assert.equal(fixComma('1,2 M lectures'), '1,2 M lectures');
  assert.equal(fixComma('52,000 views'), '52,000 views');
});

test('tiles retain the parsed credit when redundant server subtitles have been trimmed', () => {
  const tile = toTile(entry({ artist: 'Stellar, black gryph0n et baasik' }));
  assert.equal(tile.subtitle, 'Stellar, black gryph0n et baasik');
  assert.equal(tile.track.artist, tile.subtitle);
});
