import test from 'node:test';
import assert from 'node:assert/strict';
import { orderOf, withPart } from './verseOrder.js';

const verses = (tags) => tags.split(' ').map((t) => ({ verse_type: t[0], label: t.slice(1).replace('-', ''), raw_text: t.endsWith('-') ? ' ' : 'x' }));
const read = (order, tags) => {
  const { shown, left } = orderOf(order, verses(tags));
  return [shown.map((p) => p.tag).join(' '), left.join(' ')];
};

test('what is shown, as the server does it, and what never is', () => {
  assert.deepEqual(read('', 'v1 c1 v2'), ['v1 c1 v2', '']);
  assert.deepEqual(read('v1 c1 v2 c1', 'v1 c1 v2 v3'), ['v1 c1 v2 c1', 'v3']);
  assert.deepEqual(read('V1 C V2', 'v1 c1 c2 v2'), ['v1 c1 c2 v2', '']);
  assert.deepEqual(read('x9', 'v1 c1'), ['v1 c1', '']);
  assert.deepEqual(read('v1', 'v1 v1 b1-'), ['v1', '']); // two parts of one verse; a part without words
});

test('a part gets its place in the order', () => {
  assert.equal(withPart('v1 c1 v2 c1', verses('v1 c1 v2 v3'), 'v3'), 'v1 c1 v2 c1 v3');
  assert.equal(withPart('v1 c1 v2 c1', verses('v1 p1 c1 v2'), 'p1'), 'v1 p1 c1 v2 c1');
  assert.equal(withPart('v1 c1', verses('i1 v1 c1'), 'i1'), 'i1 v1 c1');
});
