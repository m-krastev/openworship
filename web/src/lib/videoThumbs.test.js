import test from 'node:test';
import assert from 'node:assert/strict';
import { VideoThumbs } from './videoThumbs.js';

const film = (id) => ({ id, thumb: `v${id}` });
const settle = () => new Promise((r) => setImmediate(r));

/** Each request waits until the test answers it. */
function setup() {
  const asked = [];
  const ready = [];
  const timers = [];
  const thumbs = new VideoThumbs((v) => ready.push(v), {
    fetch: (url) => new Promise((resolve) => asked.push({ url, answer: (status) => resolve({ ok: status === 200, status, blob: async () => null }) })),
    setTimeout: (fn) => timers.push(fn)
  });
  return { thumbs, asked, ready, timers };
}

test('asks for one at a time, and not for rows that were scrolled away', async () => {
  const { thumbs, asked, ready } = setup();
  [1, 2, 3].forEach((n) => thumbs.want(film(n)));
  assert.deepEqual(asked.map((a) => a.url), ['/api/media/1/thumb?v=v1']);
  thumbs.unwant(film(2));
  asked[0].answer(200);
  await settle();
  assert.deepEqual(asked.map((a) => a.url), ['/api/media/1/thumb?v=v1', '/api/media/3/thumb?v=v3']);
  assert.deepEqual(ready, ['v1']);
});

test('a film without a picture is asked for once', async () => {
  const { thumbs, asked, ready } = setup();
  thumbs.want(film(1));
  asked[0].answer(404);
  await settle();
  thumbs.want(film(1));
  assert.equal(asked.length, 1);
  assert.deepEqual(ready, []);
});

test('waits while a video plays', async () => {
  const { thumbs, asked, timers, ready } = setup();
  thumbs.hold(true);
  thumbs.want(film(1));
  assert.equal(asked.length, 0);
  thumbs.hold(false);
  assert.equal(asked.length, 1);
  // One started on another console a moment ago.
  asked[0].answer(503);
  await settle();
  thumbs.want(film(2));
  assert.equal(asked.length, 1);
  timers[0]();
  await settle();
  asked[1].answer(200);
  await settle();
  assert.deepEqual(ready.length, 1);
});
