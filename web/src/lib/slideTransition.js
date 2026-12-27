// How one slide gives way to the next on the projector (Settings > General). The slide that leaves
// and the one that comes move together. Only opacity, transform and clip-path: the words are not
// laid out anew while they move, which matters on an old computer.
import { cubicOut } from 'svelte/easing';

/** Every kind, and whether it goes in a direction. */
export const TRANSITIONS = {
  fade: false,
  fade_out_in: false,
  slide: true,
  float: true,
  wipe: true,
  zoom_in: false,
  zoom_out: false,
  convex: true,
  concave: true
};
export const DIRECTIONS = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] };
export const SPEEDS = { fast: 200, normal: 500, slow: 1000 };

/** From the settings: { kind, direction, ms }, or null for none. */
export function slideTransition(settings) {
  if (!(settings?.slide_transitions ?? true) || settings?.low_power) return null;
  return { kind: settings?.transition ?? 'fade', direction: settings?.transition_direction ?? 'left', ms: settings?.transition_ms ?? SPEEDS.fast };
}

/** The speed that has this time ('' = a time of its own). */
export const speedOf = (ms) => Object.keys(SPEEDS).find((k) => SPEEDS[k] === ms) ?? '';

// A slide in its place, on the 1920x1080 stage. Moved by x and y, turned (degrees), then moved
// again by x2 and y2; cut from each side (per cent).
const HOME = { x: 0, y: 0, rx: 0, ry: 0, x2: 0, y2: 0, scale: 1, opacity: 1, top: 0, right: 0, bottom: 0, left: 0 };

/** Where a slide is before it comes (past = false) or after it has gone, as a change to HOME. */
function away({ kind, direction }, past) {
  const s = past ? 1 : -1;
  const [dx, dy] = (DIRECTIONS[direction] ?? DIRECTIONS.left).map((d) => d * s);
  // About the upright axis for left and right, about the level one for up and down.
  const turn = (degrees) => ({ ry: dx * degrees, rx: 0 - dy * degrees });
  switch (kind) {
    case 'slide':
      return { x: dx * 1920, y: dy * 1080 };
    case 'float':
      return { x: dx * 160, y: dy * 160, opacity: 0 };
    case 'wipe':
      // The edge between the two moves in the direction.
      return { left: dx > 0 ? 100 : 0, right: dx < 0 ? 100 : 0, top: dy > 0 ? 100 : 0, bottom: dy < 0 ? 100 : 0 };
    case 'zoom_in':
      return { scale: past ? 1.5 : 0.5, opacity: 0 };
    case 'zoom_out':
      return { scale: past ? 0.5 : 1.5, opacity: 0 };
    case 'convex':
      return { x: dx * 1920, y: dy * 1080, ...turn(90), x2: dx * 960, y2: dy * 540, opacity: 0 };
    case 'concave':
      return { x: dx * 1920, y: dy * 1080, ...turn(-90), x2: dx * 960, y2: dy * 540, opacity: 0 };
    default:
      return { opacity: 0 };
  }
}

/** Where a slide starts (leaving = false) or ends. `back`: to an earlier slide, so the other way
    round. */
export const offStage = (how, leaving, back) => ({ ...HOME, ...away(how, leaving !== !!back) });

/** Between where it is off the stage (t = 0) and `at` (t = 1). */
export function between(how, off, at, t) {
  // One after the other: the old slide is gone before the new one comes.
  const p = how.kind === 'fade_out_in' ? Math.max(0, t * 2 - 1) : t;
  return Object.fromEntries(Object.keys(HOME).map((k) => [k, off[k] + (at[k] - off[k]) * p]));
}

export function css(s) {
  const turned = s.rx || s.ry;
  const move = `translate(${s.x}px, ${s.y}px)`;
  const transform = turned ? `perspective(2400px) ${move} rotateX(${s.rx}deg) rotateY(${s.ry}deg) translate(${s.x2}px, ${s.y2}px)` : `${move} scale(${s.scale})`;
  const cut = s.top || s.right || s.bottom || s.left ? `inset(${s.top}% ${s.right}% ${s.bottom}% ${s.left}%)` : 'none';
  return `opacity: ${s.opacity}; transform: ${transform}; clip-path: ${cut};`;
}

const coming = new WeakMap(); // element -> how it is coming in

/** Svelte transitions, with { how: slideTransition(), back }. */
export function enter(node, { how, back }) {
  if (!how) return { duration: 0 };
  const off = offStage(how, false, back);
  coming.set(node, { how, off, since: performance.now() });
  node.addEventListener('introend', () => coming.delete(node), { once: true });
  return { duration: how.ms, easing: cubicOut, css: (t) => css(between(how, off, HOME, t)) };
}

export function leave(node, { how, back, picture = false }) {
  if (!how) return { duration: 0 };
  const off = offStage(how, true, back);
  // From where it is: with quick presses it may still be on its way in.
  const c = coming.get(node);
  const at = c ? between(c.how, c.off, HOME, cubicOut(Math.min(1, (performance.now() - c.since) / c.how.ms))) : HOME;
  // A picture stays under the one that fades in over it, so that the screen doesn't darken between.
  const p = picture && how.kind === 'fade' ? (t) => Math.min(1, t / 0.4) : (t) => t;
  return { duration: how.ms, easing: cubicOut, css: (t) => css(between(how, off, at, p(t))) };
}

/** Backgrounds and the footer only fade: the background over the last one, which stays until then. */
export const fade = (node, { how }) => ({ duration: how?.ms ?? 0, css: (t) => `opacity: ${t}` });
export const stay = (node, { how }) => ({ duration: how?.ms ?? 0, css: () => 'opacity: 1' });
