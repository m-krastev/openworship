import test from 'node:test';
import assert from 'node:assert/strict';
import { DIRECTIONS, TRANSITIONS, between, css, offStage, slideTransition, speedOf } from './slideTransition.js';

const home = 'opacity: 1; transform: translate(0px, 0px) scale(1); clip-path: none;';
const all = Object.entries(TRANSITIONS).flatMap(([kind, goes]) => (goes ? Object.keys(DIRECTIONS) : ['left']).map((direction) => ({ kind, direction })));

test('from the settings', () => {
  const zoom = { slide_transitions: true, transition: 'zoom_in', transition_direction: 'up', transition_ms: 750 };
  assert.deepEqual(slideTransition(zoom), { kind: 'zoom_in', direction: 'up', ms: 750 });
  assert.deepEqual(slideTransition(null), { kind: 'fade', direction: 'left', ms: 200 });
  assert.equal(slideTransition({ ...zoom, slide_transitions: false }), null);
  assert.equal(slideTransition({ ...zoom, low_power: true }), null);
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
