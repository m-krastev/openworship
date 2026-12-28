// Rows moved by dragging their handle, with a finger or the mouse.

/** `dy` kept between the first place in the list and the last. */
export function within(heights, from, dy) {
  const sum = (part) => part.reduce((a, h) => a + h, 0);
  return Math.max(0 - sum(heights.slice(0, from)), Math.min(sum(heights.slice(from + 1)), dy));
}

/** The list with row `from` moved to `to`. */
export function moved(list, from, to) {
  const out = [...list];
  out.splice(to, 0, ...out.splice(from, 1));
  return out;
}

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
