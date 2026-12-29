import test from 'node:test';
import assert from 'node:assert/strict';
import { Pictures } from './pictures.js';

const tick = () => new Promise((r) => setTimeout(r));
function setup() {
  const asked = [];
  const done = {};
  const p = new Pictures((url) => {
    asked.push(url);
    return new Promise((r) => (done[url] = (ok = true) => r(ok ? {} : null)));
  });
  return { p, asked, done };
}

test('two at a time, what is live first', async () => {
  const { p, asked, done } = setup();
  for (const u of 'abcd') p.get(u);
  const live = p.get('live', { first: true, keep: true });
  p.get('d', { first: true });
  assert.deepEqual(asked, ['a', 'b']);
  done.a();
  await tick();
  done.b();
  await tick();
  assert.deepEqual(asked, ['a', 'b', 'd', 'live']);
  done.live();
  assert.equal(await live, true);
  assert.ok(p.has('live') && !p.has('c'));
});

test('one that another place has given up is asked for again', async () => {
  const { p, done } = setup();
  for (const u of 'ab') p.get(u);
  const came = [];
  const one = p.want('c', (ok) => came.push(['one', ok]), {});
  p.want('c', (ok) => came.push(['two', ok]), {});
  one();
  await tick();
  done.a();
  await tick();
  done.c();
  await tick();
  assert.deepEqual(came, [['two', true]]);
  assert.ok(!p.has('c'), 'kept only for a whole screen');
});

test('the same picture is asked for once; one scrolled away is not', async () => {
  const { p, asked, done } = setup();
  const both = [p.get('a'), p.get('a')];
  p.get('b', { keep: true });
  const gone = p.get('c');
  p.drop('c');
  assert.equal(await gone, null);
  done.a(false);
  assert.deepEqual(await Promise.all(both), [false, false]);
  done.b();
  await tick();
  assert.deepEqual(asked, ['a', 'b']);
  await p.get('b');
  assert.deepEqual(asked, ['a', 'b'], 'kept');
});

test('what is wanted now: asked again when the same picture was dropped elsewhere, given up when not', async () => {
  const { p, asked, done } = setup();
  p.get('a');
  p.get('b');
  const came = [];
  p.want('c', (ok) => came.push(['c', ok]));
  const giveUp = p.want('d', (ok) => came.push(['d', ok]));
  p.drop('c');
  giveUp();
  done.a();
  done.b();
  await tick();
  assert.deepEqual(asked, ['a', 'b', 'c']);
  done.c(false);
  await tick();
  assert.deepEqual(came, [['c', false]]);
  assert.equal(p.has('c'), false, 'one that can’t be loaded isn’t here');
});
