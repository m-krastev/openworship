// Run with: (cd web && npm test)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fitLines, parseObsOptions, slideHasWords } from './obs.js';

test('defaults: bottom, centred, outline (no box), reference shown, all lines', () => {
  assert.deepEqual(parseObsOptions(''), { pos: 'bottom', align: 'center', size: null, box: false, ref: true, lines: 0 });
});

test('query parameters', () => {
  const o = parseObsOptions('?box=1&pos=top&size=7.5&align=LEFT&ref=0&lines=2');
  assert.deepEqual(o, { pos: 'top', align: 'left', size: 7.5, box: true, ref: false, lines: 2 });
  assert.equal(parseObsOptions('?pos=sideways').pos, 'bottom', 'unknown values fall back');
  assert.equal(parseObsOptions('?size=999').size, 25);
  assert.equal(parseObsOptions('?size=abc').size, null);
  assert.equal(parseObsOptions('?box').box, false, 'an empty value keeps the default');
  assert.equal(parseObsOptions('?box=yes').box, true);
  assert.equal(parseObsOptions('?ref=no').ref, false);
  assert.equal(parseObsOptions('?lines=-3').lines, 0);
});

test('fitLines keeps every word', () => {
  assert.deepEqual(fitLines('a\nb\n\nc'), ['a', 'b', 'c']);
  assert.deepEqual(fitLines('a\nb\nc\nd', 2), ['a b', 'c d']);
  assert.deepEqual(fitLines('a\nb\nc\nd\ne', 2), ['a b c', 'd e']);
  assert.deepEqual(fitLines('a\nb', 3), ['a', 'b']);
  assert.deepEqual(fitLines('{it}a{br}b{/it}', 1), ['{it}a b{/it}']);
  assert.deepEqual(fitLines(''), []);
  assert.deepEqual(fitLines('НАД ВСИЧКО;\n[--}{--]\nТИ БЕ ТУК[---]x'), ['НАД ВСИЧКО;', 'ТИ БЕ ТУК', 'x']);
});

test('only slides with words go on the stream', () => {
  const song = { kind: 'song' };
  assert.equal(slideHasWords(song, { text: 'Алилуя' }), true);
  assert.equal(slideHasWords(song, { text: '   ' }), false);
  assert.equal(slideHasWords({ kind: 'image' }, { text: 'IMG_1.jpg', image: '/p/IMG_1.jpg' }), false);
  assert.equal(slideHasWords({ kind: 'presentation' }, { text: 'Slide 1' }), false);
  assert.equal(slideHasWords({ kind: 'media' }, { text: '' }), false);
  assert.equal(slideHasWords(null, null), false);
});
