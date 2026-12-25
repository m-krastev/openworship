import { test } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { ask, question } from './ask.js';

test('a question waits for its answer and then goes away', async () => {
  const p = ask('Delete song “X”?', 'Delete song');
  const q = get(question);
  assert.deepEqual([q.text, q.yes, q.danger], ['Delete song “X”?', 'Delete song', true]);
  q.answer(true);
  assert.equal(await p, true);
  assert.equal(get(question), null);
});

test('a newer question answers the older one with no, and a late answer changes nothing', async () => {
  const first = ask('One?', 'Yes');
  const old = get(question);
  const second = ask('Two?', 'Yes', { danger: false });
  assert.equal(await first, false);
  old.answer(true);
  assert.equal(get(question).text, 'Two?');
  get(question).answer(false);
  assert.equal(await second, false);
});
