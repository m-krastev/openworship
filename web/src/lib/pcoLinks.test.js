import { test } from 'node:test';
import assert from 'node:assert/strict';
import { linkState, songLabel, bulkLinks, withLink, pickerQuery } from './pcoLinks.js';

const sugg = (song_id, strong, title = 't', songbook = 'Песни 79') => ({ song_id, title, songbook, strong, score: strong ? 1 : 0.6, reasons: [] });

test('link states', () => {
  assert.equal(linkState(null), 'none');
  assert.equal(linkState({ id: '1', link: null, suggestions: [] }), 'none');
  assert.equal(linkState({ id: '1', link: { song_id: 336, broken: false }, suggestions: [] }), 'linked');
  assert.equal(linkState({ id: '1', link: { song_id: 336, broken: true }, suggestions: [] }), 'broken');
  assert.equal(linkState({ id: '1', link: null, suggestions: [sugg(336, true)] }), 'suggested');
  assert.equal(linkState({ id: '1', link: null, suggestions: [sugg(336, false)] }), 'possible');
});

test('labels', () => {
  assert.equal(songLabel({ title: '79-mrazen-i-syden', songbook: 'Песни 79' }), '79-mrazen-i-syden (Песни 79)');
  assert.equal(songLabel({ title: 'ЙЕШУА', songbook: '' }), 'ЙЕШУА');
});

test('link all takes strong first suggestions of unlinked songs, once each', () => {
  const songs = [
    { id: '7118074', title: '79.MРАЗЕН И СЪДЕН', link: null, suggestions: [sugg(336, true)] },
    { id: '7118074', title: '79.MРАЗЕН И СЪДЕН', link: null, suggestions: [sugg(336, true)] }, // same song twice in a plan
    { id: '9389120', title: '185. СПАСИТЕЛ', link: { song_id: 124, broken: false }, suggestions: [sugg(124, true)] },
    { id: '1', title: 'weak', link: null, suggestions: [sugg(5, false)] },
    { id: '2', title: 'broken', link: { song_id: 9, broken: true }, suggestions: [sugg(10, true)] },
    null
  ];
  assert.deepEqual(bulkLinks(songs), [
    { pco_song_id: '7118074', song_id: 336, pco_title: '79.MРАЗЕН И СЪДЕН' },
    { pco_song_id: '2', song_id: 10, pco_title: 'broken' }
  ]);
});

test('withLink only touches that song', () => {
  const a = { id: '1', link: null };
  const b = { id: '2', link: null };
  assert.equal(withLink(a, '2', { song_id: 3 }), a);
  assert.deepEqual(withLink(b, '2', { song_id: 3 }), { id: '2', link: { song_id: 3 } });
});

test('picker query', () => {
  assert.equal(pickerQuery('79.MРАЗЕН И СЪДЕН'), '79');
  assert.equal(pickerQuery('100.  С ЛЮБОВ И СИЛА'), '100');
  assert.equal(pickerQuery('ЙЕШУА'), 'ЙЕШУА');
  assert.equal(pickerQuery('204'), '204');
});
