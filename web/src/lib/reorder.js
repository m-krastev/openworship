// Rows moved by dragging their handle, with a finger or the mouse.

/** Where a row dragged `dy` pixels lands: the rows' heights, the row's index -> its new index. */
export function landing(heights, from, dy) {
  let to = from;
  let passed = 0;
  const step = Math.sign(dy);
  while (step && heights[to + step] !== undefined && Math.abs(dy) > passed + heights[to + step] / 2) {
    to += step;
    passed += heights[to];
  }
  return to;
}

/** How far the other rows move aside while row `from` hangs over `to`. */
export function aside(index, from, to, height) {
  if (index > from && index <= to) return -height;
  if (index < from && index >= to) return height;
  return 0;
}
