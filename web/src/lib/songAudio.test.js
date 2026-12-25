import test from 'node:test';
import assert from 'node:assert/strict';
import { afterSave, changeRequest, entry, fileName, moved } from './songAudio.js';
import { SONG_AUDIO_STRINGS } from './i18n_song_audio.js';

test('the request names linked files by id, library files by media id, picked files by path', () => {
  const items = [entry({ id: 5, name: 'a.mp3', missing: true }), entry({ media_id: 2, name: 'b.mp3' }), entry({ path: 'C:\\x\\c.mp3', name: 'c.mp3' })];
  assert.deepEqual(changeRequest(items, [entry({ id: 9, name: 'z.mp3' })]), {
    items: [{ id: 5, name: 'a.mp3' }, { media_id: 2 }, { path: 'C:\\x\\c.mp3' }],
    removed: [{ id: 9, name: 'z.mp3' }]
  });
});

test('moving stops at both ends', () => {
  assert.deepEqual(moved(['a', 'b', 'c'], 0, 1), ['b', 'a', 'c']);
  assert.deepEqual(moved(['a', 'b'], 0, -1), ['a', 'b']);
  assert.deepEqual(moved(['a', 'b'], 1, 1), ['a', 'b']);
});

test('what could not be added stays in its place with the reason', () => {
  const items = [entry({ id: 1, name: 'a' }), entry({ path: '/gone', name: 'gone' }), entry({ path: '/b', name: 'b' })];
  const res = { audio: [{ id: 1, name: 'a' }, { id: 7, name: 'b' }, { id: 8, name: 'from OpenLP' }], failed: [{ index: 1, reason: 'missing' }] };
  const out = afterSave(items, res);
  assert.deepEqual(out.map((i) => [i.id, i.name, i.reason]), [[1, 'a', undefined], [undefined, 'gone', 'missing'], [7, 'b', undefined], [8, 'from OpenLP', undefined]]);
  assert.equal(new Set(out.map((i) => i.key)).size, 4);
});

test('file names of both kinds of path', () => {
  assert.equal(fileName('C:\\Музика\\а.mp3'), 'а.mp3');
  assert.equal(fileName('/m/a b.mp3'), 'a b.mp3');
});

test('both languages have the same strings', () => {
  assert.deepEqual(Object.keys(SONG_AUDIO_STRINGS.bg), Object.keys(SONG_AUDIO_STRINGS.en));
});
