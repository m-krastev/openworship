import test from 'node:test';
import assert from 'node:assert/strict';
import { aside, landing, moved, within } from './reorder.js';

test('a row lands past the rows it covers by half', () => {
  const h = [60, 60, 100, 60];
  assert.equal(landing(h, 0, 0), 0);
  assert.equal(landing(h, 0, 29), 0);
  assert.equal(landing(h, 0, 31), 1);
  assert.equal(landing(h, 0, 109), 1);
  assert.equal(landing(h, 0, 111), 2);
  assert.equal(landing(h, 0, 9999), 3);
  assert.equal(landing(h, 3, -51), 2);
  assert.equal(landing(h, 3, -9999), 0);
  assert.deepEqual([within(h, 0, 9999), within(h, 0, -5), within(h, 3, -9999), within(h, 1, 30)], [220, 0, -220, 30]);
  assert.deepEqual([moved('abcd'.split(''), 0, 2).join(''), moved('abcd'.split(''), 3, 1).join('')], ['bcad', 'adbc']);
  assert.deepEqual([0, 1, 2, 3].map((i) => aside(i, 0, 2, 60)), [0, -60, -60, 0]);
  assert.deepEqual([0, 1, 2, 3].map((i) => aside(i, 3, 1, 60)), [0, 60, 60, 0]);
});
