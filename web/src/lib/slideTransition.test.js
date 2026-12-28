import test from 'node:test';
import assert from 'node:assert/strict';
import { DIRECTIONS, TRANSITIONS, between, css, leave, offStage, slideTransition, speedOf, steps } from './slideTransition.js';

const home = 'opacity: 1; transform: translate(0px, 0px) scale(1);';
const all = Object.entries(TRANSITIONS).flatMap(([kind, goes]) => (goes ? Object.keys(DIRECTIONS) : ['left']).map((direction) => ({ kind, direction })));

test('from the settings', () => {
  const zoom = { slide_transitions: true, transition: 'zoom_in', transition_direction: 'up', transition_ms: 750 };
  assert.deepEqual(slideTransition(zoom), { kind: 'zoom_in', direction: 'up', ms: 750 });
  assert.deepEqual(slideTransition(null), { kind: 'fade', direction: 'left', ms: 200 });
  assert.equal(slideTransition({ ...zoom, slide_transitions: false }), null);
  assert.equal(slideTransition({ ...zoom, low_power: true }), null);
  assert.deepEqual([99999, -5, '', 'x', 750].map((transition_ms) => slideTransition({ transition_ms }).ms), [3000, 0, 0, 0, 750]);
  assert.equal(speedOf(500), 'normal');
  assert.equal(speedOf(450), '');
});

test('the new slide follows the old one', () => {
  const at = (kind, direction, leaving) => offStage({ kind, direction }, leaving, false);
  assert.deepEqual([at('slide', 'left', true).x, at('slide', 'left', false).x], [-1920, 1920]);
  assert.deepEqual([at('slide', 'up', true).y, at('slide', 'up', false).y], [-1080, 1080]);
  // The words that come are cut where those that leave still are.
  assert.deepEqual([at('wipe', 'left', true).right, at('wipe', 'left', false).left], [100, 100]);
  assert.deepEqual([at('wipe', 'down', true).top, at('wipe', 'down', false).bottom], [100, 100]);
});

test('every kind is out of sight off the stage, in its place on it, and goes back the other way', () => {
  for (const how of all) {
    const name = `${how.kind} ${how.direction}`;
    for (const leaving of [true, false]) {
      const off = offStage(how, leaving, false);
      assert.deepEqual(off, offStage(how, !leaving, true), name);
      const gone = off.opacity === 0 || Math.abs(off.x) >= 1920 || Math.abs(off.y) >= 1080 || off.top + off.right + off.bottom + off.left === 100;
      assert.ok(gone, name);
      assert.equal(css(between(how, off, offStage({ kind: 'slide' }, leaving, false), 0)), css(off), name);
      const at = { ...offStage({ kind: 'fade' }, leaving, false), opacity: 1 };
      assert.equal(css(between(how, off, at, 1)), home, name);
      assert.doesNotMatch(css(between(how, off, at, 0.3)), /NaN|undefined/, name);
    }
  }
});

test('every change is a new one, also back to what is still leaving', () => {
  const how = { kind: 'slide', direction: 'left', ms: 1000 };
  const step = steps();
  const a = step('a', how);
  assert.equal(step('a', null), a, 'other settings alone change nothing');
  const b = step('b', how);
  const again = step('a', how, true);
  assert.equal(new Set([a.n, b.n, again.n]).size, 3);
  assert.deepEqual([b.back, again.back, again.how], [false, true, how]);
  assert.equal(step('b', null).how, null);
});

test('under black everything changes at once; words that are hidden only fade', () => {
  const how = { kind: 'convex', direction: 'left', ms: 1000 };
  const fade = { ...how, kind: 'fade' };
  const step = steps();
  const a = step('a', how);
  assert.equal(step('a', how, false, 'black'), a, 'it stays under the black');
  assert.equal(step('b', how, false, 'black').how, null);
  const b = step('b', how);
  assert.equal(b.how, null);
  assert.deepEqual(step('c', how).how, how, 'and is over with it');
  // Black goes and the next slide comes in one step.
  step('c', how, false, 'black');
  assert.equal(step('d', how).how, null);
  assert.deepEqual(step('', how, false, 'blank').how, fade);
  assert.deepEqual(step('d', how).how, fade);
  assert.equal(step('', null, false, 'blank').how, null);
});

test('after hidden words others come alone, the same ones over themselves', () => {
  const how = { kind: 'slide', direction: 'left', ms: 1000 };
  const step = steps();
  assert.equal(step('a', how).alone, false);
  assert.equal(step('', how, false, 'blank').alone, true);
  assert.equal(step('b', how).alone, true, 'nothing of the old words with the new ones');
  assert.equal(step('c', how).alone, false);
  step('', how, false, 'blank');
  assert.equal(step('c', how).alone, false);
});

test('out and in: each half as long as the other', () => {
  const style = { visibility: '' };
  const parentNode = {};
  const nodes = [0, 1, 2].map(() => ({ parentNode, isConnected: true, style: { ...style } }));
  const how = { kind: 'fade_out_in', ms: 200 };
  const out = nodes.map((n) => leave(n, { how }))[0];
  const seen = (elapsed) => Number(/opacity: ([\d.e-]+)/.exec(out.css(1 - out.easing(elapsed)))[1]);
  assert.ok(Math.abs(seen(0.25) - 0.5) < 0.01);
  assert.equal(seen(0.5), 0);
  assert.deepEqual(nodes.map((n) => n.style.visibility), ['hidden', '', ''], 'no more than two leave at a time');
});
