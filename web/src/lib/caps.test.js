import test from 'node:test';
import assert from 'node:assert/strict';
import { capsForItem, capsForSlide } from './caps.js';

test('ALL CAPS is for song lyrics only', () => {
  assert.equal(capsForSlide(true, { section_type: 'verse', text: 'a' }), true);
  assert.equal(capsForSlide(true, { section_type: 'other', text: 'a' }), true);
  assert.equal(capsForSlide(true, { section_type: 'bible', text: 'a' }), false);
  assert.equal(capsForSlide(true, { section_type: 'custom', text: 'a' }), false);
  assert.equal(capsForSlide(true, { section_type: 'other', image: 'x.jpg' }), false);
  assert.equal(capsForSlide(false, { section_type: 'verse' }), false);
  assert.equal(capsForSlide(true, null), false);
  assert.equal(capsForItem(true, { kind: 'song' }), true);
  assert.equal(capsForItem(true, { kind: 'bible' }), false);
  assert.equal(capsForItem(true, { kind: 'custom' }), false);
  assert.equal(capsForItem(false, { kind: 'song' }), false);
});
