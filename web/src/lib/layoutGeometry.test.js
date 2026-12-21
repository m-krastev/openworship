import { test } from 'node:test';
import assert from 'node:assert/strict';
import { NUDGE, NUDGE_BIG, createHistory, moveRect, nudgeRect, resizeRect, snapLines, snapMove, snapResize, toPercent } from './layoutGeometry.js';

const r = (x, y, w, h) => ({ x, y, w, h });

test('moving keeps the whole item on the canvas', () => {
  assert.deepEqual(moveRect(r(10, 10, 20, 20), 5, -3), r(15, 7, 20, 20));
  assert.deepEqual(moveRect(r(70, 70, 20, 20), 50, 50), r(80, 80, 20, 20));
  assert.deepEqual(moveRect(r(5, 5, 20, 20), -50, -50), r(0, 0, 20, 20));
});

test('resizing moves only the dragged edges', () => {
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'se', 5, 10), r(10, 10, 25, 30));
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'nw', 5, 5), r(15, 15, 15, 15));
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'e', 5, 99), r(10, 10, 25, 20), 'e ignores dy');
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'n', 99, -5), r(10, 5, 20, 25), 'n ignores dx');
});

test('resizing stops at the minimum size and at the canvas edges', () => {
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'w', 50, 0), r(29, 10, 1, 20));
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 's', 0, -50), r(10, 10, 20, 1));
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'se', 200, 200), r(10, 10, 90, 90));
  assert.deepEqual(resizeRect(r(10, 10, 20, 20), 'nw', -200, -200), r(0, 0, 30, 30));
});

test('snap lines: canvas edges and centre, and every other item', () => {
  assert.deepEqual(snapLines([], 'x'), [0, 50, 100]);
  assert.deepEqual(snapLines([r(10, 20, 30, 40)], 'x'), [0, 50, 100, 10, 25, 40]);
  assert.deepEqual(snapLines([r(10, 20, 30, 40)], 'y'), [0, 50, 100, 20, 40, 60]);
});

test('a moved item snaps its centre to the canvas centre, with a guide', () => {
  const { rect, guides } = snapMove(r(39, 10, 20, 10), [], 2, 2);
  assert.equal(rect.x, 40, 'centre 49 -> 50');
  assert.deepEqual(guides, [{ axis: 'x', pos: 50 }]);
});

test('a moved item snaps its edges to another item and to the canvas edge', () => {
  const other = r(50, 50, 20, 20);
  const { rect, guides } = snapMove(r(29.4, 89.2, 20, 10), [other], 1, 1);
  assert.equal(rect.x, 30, 'right edge 49.4 -> 50 (the other item\'s left edge)');
  assert.equal(rect.y, 90, 'bottom edge 99.2 -> 100');
  assert.deepEqual(guides, [{ axis: 'x', pos: 50 }, { axis: 'y', pos: 100 }]);
});

test('no snapping outside the threshold', () => {
  const { rect, guides } = snapMove(r(20, 20, 10, 10), [], 1, 1);
  assert.deepEqual(rect, r(20, 20, 10, 10));
  assert.deepEqual(guides, []);
});

test('the nearest line wins', () => {
  const { rect } = snapMove(r(48.5, 0.5, 2, 2), [r(51, 30, 10, 10)], 2, 2);
  // left 48.5 -> 50 is 1.5 away; centre 49.5 -> 50 and right 50.5 -> 51 are both 0.5: the first wins.
  assert.equal(rect.x, 49);
  assert.equal(rect.y, 0);
});

test('resizing snaps only the dragged edge', () => {
  const { rect, guides } = snapResize(r(10, 10, 39.2, 20), 'e', [], 1, 1);
  assert.deepEqual(rect, r(10, 10, 40, 20), 'right edge 49.2 -> 50');
  assert.deepEqual(guides, [{ axis: 'x', pos: 50 }]);
  const nw = snapResize(r(0.6, 49.4, 20, 20), 'nw', [], 1, 1);
  assert.deepEqual(nw.rect, r(0, 50, 20.6, 19.4));
});

test('arrow keys nudge, Shift nudges further, other keys do nothing', () => {
  assert.deepEqual(nudgeRect(r(10, 10, 5, 5), 'ArrowRight'), r(10 + NUDGE, 10, 5, 5));
  assert.deepEqual(nudgeRect(r(10, 10, 5, 5), 'ArrowUp', true), r(10, 10 - NUDGE_BIG, 5, 5));
  assert.deepEqual(nudgeRect(r(0, 0, 5, 5), 'ArrowLeft'), r(0, 0, 5, 5), 'not past the edge');
  assert.equal(nudgeRect(r(0, 0, 5, 5), 'a'), null);
});

test('pointer positions in percent of the canvas', () => {
  assert.deepEqual(toPercent(150, 100, { left: 100, top: 50, width: 200, height: 100 }), { x: 25, y: 50 });
  assert.deepEqual(toPercent(1, 1, { left: 0, top: 0, width: 0, height: 0 }), { x: 0, y: 0 });
});

test('undo history: deep copies, newest first, a limit', () => {
  const h = createHistory(3);
  const items = [{ id: 'a', x: 1 }];
  h.push(items);
  items[0].x = 2; // later changes don't reach the saved copy
  h.push(items);
  h.push(items); // the same as the last: not saved twice
  assert.equal(h.size, 2);
  assert.deepEqual(h.undo(), [{ id: 'a', x: 2 }]);
  assert.deepEqual(h.undo(), [{ id: 'a', x: 1 }]);
  assert.equal(h.undo(), null);
  for (let i = 0; i < 5; i++) h.push([{ i }]);
  assert.equal(h.size, 3);
  assert.deepEqual(h.undo(), [{ i: 4 }]);
});
