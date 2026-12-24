import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildChordSheet } from './chordSheet.js';
import { tr } from './i18n.js';

const SAMPLE = {
  title: 'Велик е Господ',
  alternate_title: 'Great Is the Lord',
  authors: ['Иван Петров'],
  verse_order: 'v1 c1 v1',
  copyright: '2001 Песни',
  ccli_number: '123456',
  comments: 'Бавно',
  verses: [
    { verse_type: 'v', label: '1', raw_text: '[G]Велик е Господ, [D]славен е Той' },
    { verse_type: 'c', label: '1', raw_text: '[C]Алилуя, [Em7]слава на [D]Бога!' }
  ]
};

test('buildChordSheet transposes chords and shows original/target key', () => {
  const sheet = buildChordSheet(SAMPLE, { steps: 2, notation: 'english', showChords: true }, { t: (k) => tr('en', k), lang: 'en' });
  assert.equal(sheet.hasChords, true);
  assert.equal(sheet.originalKey, 'G');
  assert.equal(sheet.currentKey, 'A');
  // G -> A, D -> E, C -> D, Em7 -> F#m7
  assert.match(sheet.body, /<span class="ch">A<\/span>/);
  assert.match(sheet.body, /<span class="ch">E<\/span>/);
  assert.match(sheet.body, /<span class="ch">F#m7<\/span>/);
  assert.match(sheet.body, /V1 · C1 · V1/);
  assert.match(sheet.body, /CCLI 123456/);
});

test('buildChordSheet strips chords cleanly when showChords is false', () => {
  const sheet = buildChordSheet(SAMPLE, { steps: 0, showChords: false }, { t: (k) => tr('bg', k), lang: 'bg' });
  assert.doesNotMatch(sheet.body, /class="ch"/);
  assert.doesNotMatch(sheet.body, /\[G\]/);
  assert.match(sheet.body, /Велик е Господ, славен е Той/);
});

test('buildChordSheet supports German notation (H for B)', () => {
  const song = {
    title: 'Test',
    verses: [{ verse_type: 'v', label: '1', raw_text: '[G]Hello [B]world' }]
  };
  const sheet = buildChordSheet(song, { steps: 0, notation: 'german', showChords: true }, { t: (k) => tr('en', k) });
  // In German notation, B is Bb; transposing up +1 from G -> Ab, B(=Bb) -> H(=B)
  const up = buildChordSheet(song, { steps: 1, notation: 'german', showChords: true }, { t: (k) => tr('en', k) });
  assert.equal(sheet.originalKey, 'G');
  assert.match(up.body, /<span class="ch">H<\/span>/);
});
