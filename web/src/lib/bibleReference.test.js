import test from 'node:test';
import assert from 'node:assert/strict';
import { looksLikeReference } from './bibleReference.js';

test('a book and a chapter, or words', () => {
  for (const q of ['Йоан 3:16', 'Йоан3', '1 Кор 13', '1Кор 13:4', '1. Kor 13,4-7', '1.Kor 13', '1-е Коринфянам 13:4', 'Joh 3,16', 'i kor 13', ' Псалм 23 ']) {
    assert.equal(looksLikeReference(q), true, q);
  }
  for (const q of ['', 'любов', '1 Кор', '12', '12 13', '3:16', '. Kor 13', '12 апостоли']) {
    assert.equal(looksLikeReference(q), false, q);
  }
});
