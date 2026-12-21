import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_NOTE_CHARS, cleanNote, noteOf, noteScope, notesAt } from './slideNotes.js';

const teamNotes = { preview: { 1: 'Twice' }, live: {}, service: [{}, { 0: 'Read slowly' }] };

test('notes by place', () => {
  assert.deepEqual(notesAt(teamNotes, 'preview'), { 1: 'Twice' });
  assert.deepEqual(notesAt(teamNotes, 'service', 1), { 0: 'Read slowly' });
  assert.deepEqual(notesAt(teamNotes, 'service', 7), {});
  assert.deepEqual(notesAt(undefined, 'live'), {}, 'an older server sends no notes');
  assert.equal(noteOf(teamNotes.preview, 1), 'Twice');
  assert.equal(noteOf(teamNotes.preview, 0), '');
  assert.equal(noteOf(null, 0), '');
});

test('scope mirrors the server: song verse, custom slide, or this item', () => {
  const song = { kind: 'song', source_id: 336, slides: [{ openlp_key: 'c1' }, { openlp_key: null }] };
  assert.equal(noteScope(song, 0), 'song');
  assert.equal(noteScope(song, 1), 'item');
  assert.equal(noteScope({ ...song, source_id: null }, 0), 'item', 'a song from a service file, not in the library');
  assert.equal(noteScope({ kind: 'custom', source_id: 5, slides: [{}] }, 0), 'custom');
  assert.equal(noteScope({ kind: 'bible', source_id: null, slides: [{}] }, 0), 'item');
  assert.equal(noteScope(song, 5), null);
});

test('notes are cleaned like the server does', () => {
  assert.equal(cleanNote('  band\n repeats   the chorus\ttwice '), 'band repeats the chorus twice');
  assert.equal(cleanNote(null), '');
  assert.equal([...cleanNote('я'.repeat(500))].length, MAX_NOTE_CHARS);
});
