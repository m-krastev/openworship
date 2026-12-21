// Moving, resizing and snapping items in the layout editor (LayoutEditor.svelte). Everything
// is in percent of the canvas (x and w of its width, y and h of its height), so the editor's
// size on screen doesn't matter; pixel thresholds are turned into percent by the caller.

import { MIN_SIZE, clampRect } from './layoutItems.js';

const round2 = (v) => Math.round(v * 100) / 100;

export const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

/** Arrow-key steps in percent: a small nudge, and a big one with Shift. */
export const NUDGE = 0.5;
export const NUDGE_BIG = 5;

/** The rectangle moved by (dx, dy), kept whole on the canvas. */
export function moveRect(r, dx, dy) {
  return {
    ...r,
    x: round2(Math.min(100 - r.w, Math.max(0, r.x + dx))),
    y: round2(Math.min(100 - r.h, Math.max(0, r.y + dy)))
  };
}

/** The rectangle with the edges of `handle` ("n", "se", ...) dragged by (dx, dy). The other
    edges stay where they are; it never gets smaller than MIN_SIZE or leaves the canvas. */
export function resizeRect(r, handle, dx, dy, min = MIN_SIZE) {
  let left = r.x;
  let top = r.y;
  let right = r.x + r.w;
  let bottom = r.y + r.h;
  if (handle.includes('w')) left = Math.min(right - min, Math.max(0, left + dx));
  if (handle.includes('e')) right = Math.max(left + min, Math.min(100, right + dx));
  if (handle.includes('n')) top = Math.min(bottom - min, Math.max(0, top + dy));
  if (handle.includes('s')) bottom = Math.max(top + min, Math.min(100, bottom + dy));
  return { ...r, x: round2(left), y: round2(top), w: round2(right - left), h: round2(bottom - top) };
}

/** Lines an item can snap to on one axis: the canvas edges and centre, and the edges and
    centres of the other items. */
export function snapLines(others, axis) {
  const lines = [0, 50, 100];
  for (const o of others || []) {
    const start = axis === 'x' ? o.x : o.y;
    const size = axis === 'x' ? o.w : o.h;
    lines.push(round2(start), round2(start + size / 2), round2(start + size));
  }
  return lines;
}

/** The closest (line - point) within `threshold` over the given points, or null. */
function nearest(points, lines, threshold) {
  let best = null;
  for (const p of points) {
    for (const l of lines) {
      const d = l - p;
      if (Math.abs(d) <= threshold && (best == null || Math.abs(d) < Math.abs(best.d))) best = { d, line: l };
    }
  }
  return best;
}

/**
 * A moved rectangle snapped: on each axis its start, centre or end jumps to the nearest line
 * within the threshold. Returns the rectangle and the guides to draw
 * ([{ axis: 'x' | 'y', pos }], in percent).
 */
export function snapMove(r, others, thrX, thrY) {
  const out = { ...r };
  const guides = [];
  const sx = nearest([r.x, r.x + r.w / 2, r.x + r.w], snapLines(others, 'x'), thrX);
  if (sx) {
    out.x = round2(Math.min(100 - r.w, Math.max(0, r.x + sx.d)));
    guides.push({ axis: 'x', pos: sx.line });
  }
  const sy = nearest([r.y, r.y + r.h / 2, r.y + r.h], snapLines(others, 'y'), thrY);
  if (sy) {
    out.y = round2(Math.min(100 - r.h, Math.max(0, r.y + sy.d)));
    guides.push({ axis: 'y', pos: sy.line });
  }
  return { rect: out, guides };
}

/** A resized rectangle snapped: only the edges being dragged snap. */
export function snapResize(r, handle, others, thrX, thrY, min = MIN_SIZE) {
  let left = r.x;
  let top = r.y;
  let right = r.x + r.w;
  let bottom = r.y + r.h;
  const guides = [];
  const lx = snapLines(others, 'x');
  const ly = snapLines(others, 'y');
  const snapEdge = (v, lines, thr, axis) => {
    const s = nearest([v], lines, thr);
    if (!s) return v;
    guides.push({ axis, pos: s.line });
    return s.line;
  };
  if (handle.includes('w')) left = Math.min(right - min, snapEdge(left, lx, thrX, 'x'));
  if (handle.includes('e')) right = Math.max(left + min, snapEdge(right, lx, thrX, 'x'));
  if (handle.includes('n')) top = Math.min(bottom - min, snapEdge(top, ly, thrY, 'y'));
  if (handle.includes('s')) bottom = Math.max(top + min, snapEdge(bottom, ly, thrY, 'y'));
  return { rect: { ...r, x: round2(left), y: round2(top), w: round2(right - left), h: round2(bottom - top) }, guides };
}

/** Arrow key -> the rectangle nudged (Shift: the big step); null for other keys. */
export function nudgeRect(r, key, big = false) {
  const step = big ? NUDGE_BIG : NUDGE;
  const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[key];
  return d ? moveRect(r, d[0], d[1]) : null;
}

/** A pointer position (clientX/Y) in percent of a canvas element's box. */
export function toPercent(clientX, clientY, box) {
  return {
    x: box.width > 0 ? ((clientX - box.left) / box.width) * 100 : 0,
    y: box.height > 0 ? ((clientY - box.top) / box.height) * 100 : 0
  };
}

/** The rectangle as it should be stored (rounded and on the canvas). */
export function finishRect(r) {
  return clampRect(r);
}

/** Undo within one editing session: snapshots of the item list, newest last. */
export function createHistory(limit = 100) {
  const stack = [];
  return {
    /** Remember `items` as they were before a change. */
    push(items) {
      const s = JSON.stringify(items);
      if (stack[stack.length - 1] === s) return;
      stack.push(s);
      if (stack.length > limit) stack.shift();
    },
    /** The items before the last change, or null when there is nothing to undo. */
    undo() {
      const s = stack.pop();
      return s == null ? null : JSON.parse(s);
    },
    get size() {
      return stack.length;
    },
    clear() {
      stack.length = 0;
    }
  };
}
