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
    setTimeout: (fn) => timers.push(fn),
    clearTimeout: (n) => n && (timers[n - 1] = null)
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

test('after a 503 only what is still on screen is asked for again', async () => {
  const { thumbs, asked, timers } = setup();
  thumbs.want(film(1));
  thumbs.unwant(film(1)); // scrolled away while the server was at it
  asked[0].answer(503);
  await settle();
  timers[0]();
  assert.equal(asked.length, 1);
  // Still there: at the back of the queue.
  thumbs.want(film(1));
  thumbs.want(film(2));
  asked[1].answer(503);
  await settle();
  timers[1]();
  assert.deepEqual(asked.slice(1).map((a) => a.url), ['/api/media/1/thumb?v=v1', '/api/media/2/thumb?v=v2']);
});

test('the wait ends with the video, and nothing is left running when the list is closed', async () => {
  const { thumbs, asked, timers } = setup();
  thumbs.want(film(1));
  asked[0].answer(503);
  await settle();
  thumbs.hold(true);
  assert.deepEqual(timers, [null]);
  thumbs.hold(false);
  assert.equal(asked.length, 2, 'at once, not after the rest of the wait');
  thumbs.hold(true); // closed, with a request on its way
  asked[1].answer(503);
  await settle();
  assert.deepEqual(timers, [null]);
  assert.equal(asked.length, 2);
});

test('a console that was logged out does not go on asking', async () => {
  const { thumbs, asked, timers } = setup();
  thumbs.want(film(1));
  asked[0].answer(401);
  await settle();
  thumbs.want(film(1));
  assert.equal(asked.length, 1);
  assert.deepEqual(timers, []);
});
