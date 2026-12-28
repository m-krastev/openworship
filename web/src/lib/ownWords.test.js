import { test } from 'node:test';
import assert from 'node:assert/strict';
import { intoOther, sameVerse } from './ownWords.js';

const now = (text) => text.split(' ').map((x) => ({ tag: x.split('=')[0], raw_text: x.split('=')[1] }));
const opened = { tags: ['V1', 'C1', 'V2', 'C1'], had: ['a', 'r', 'b', 'r'] };
const slides = (...texts) => texts.map((text, from) => ({ from, text }));

test('the same verse, and the same one of several', () => {
  assert.deepEqual([0, 1, 2, 3].map((i) => sameVerse(i, opened.tags, ['I1', 'V1', 'C1', 'V2', 'C1'])), [1, 2, 3, 4]);
  assert.deepEqual([0, 1, 2, 3].map((i) => sameVerse(i, opened.tags, ['C1', 'V1'])), [1, 0, 1, 0]);
});

test('what both changed is kept, and of the same slide what was typed here', () => {
  const texts = (list) => list.map((s) => s.text).join(' ');
  // The other one changed V1; here V2.
  assert.equal(texts(intoOther(opened, slides('a', 'r', 'mine', 'r'), now('V1=theirs C1=r V2=b C1=r'))), 'theirs r mine r');
  assert.equal(texts(intoOther(opened, slides('a', 'r', 'mine', 'r'), now('V1=a C1=r V2=theirs C1=r'))), 'a r mine r');
  // The other one put V2 first and left the last chorus out.
  assert.deepEqual(intoOther(opened, slides('mine', 'r', 'b', 'r'), now('V2=b V1=a C1=r')), [{ from: 0, text: 'b' }, { from: 1, text: 'mine' }, { from: 2, text: 'r' }]);
  // Put in another order here.
  const turned = [{ from: 2, text: 'b' }, { from: 0, text: 'mine' }];
  assert.deepEqual(intoOther(opened, turned, now('V1=a C1=r V2=theirs C1=r')), [{ from: 2, text: 'theirs' }, { from: 0, text: 'mine' }]);
});
