// How one slide gives way to the next on the projector (Settings > General). The slide that leaves
// and the one that comes move together. Only opacity, transform and clip-path: the words are not
// laid out anew while they move, which matters on an old computer.
import { cubicOut, linear } from 'svelte/easing';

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
/** As the server has it (src/model.rs). While a time is being typed in Settings it can be anything. */
const MOST_MS = 3000;

/** From the settings: { kind, direction, ms }, or null for none. */
export function slideTransition(settings) {
  if (!(settings?.slide_transitions ?? true) || settings?.low_power) return null;
  return { kind: settings?.transition ?? 'fade', direction: settings?.transition_direction ?? 'left', ms: Math.min(MOST_MS, Math.max(0, Number(settings?.transition_ms ?? SPEEDS.fast) || 0)) };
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

/** `cuts`: a wipe. (The others go without a clip-path: cheaper to draw.) */
export function css(s, cuts = false) {
  const turned = s.rx || s.ry;
  const move = `translate(${s.x}px, ${s.y}px)`;
  const transform = turned ? `perspective(2400px) ${move} rotateX(${s.rx}deg) rotateY(${s.ry}deg) translate(${s.x2}px, ${s.y2}px)` : `${move} scale(${s.scale})`;
  const cut = cuts ? ` clip-path: inset(${s.top}% ${s.right}% ${s.bottom}% ${s.left}%);` : '';
  return `opacity: ${s.opacity}; transform: ${transform};${cut}`;
}

/** Fading out and then in, each takes its half of the time evenly. */
const easingOf = (how) => (how.kind === 'fade_out_in' ? linear : cubicOut);

/**
 * Numbers what is on the screen: a new number with every change of `key`, also back to what is still
 * on its way out. For {#key}: Svelte would bring that one back in its old place, under the others,
 * and end it later in the way that was asked for then.
 *
 * `cover`: 'black' (nothing of it can be seen), 'blank' (hidden, the background stays) or ''. What
 * changes under black, or together with it, changes at once: nothing of the old slide may be left
 * when it goes away. Words that are hidden or come back only fade, and what was still on its way out
 * before them goes at once (`alone`); not when the same words come back, which fade over themselves.
 */
export function steps() {
  let last = { key: '', n: 0, how: null, back: false, alone: false };
  let was = '';
  let hidden = ''; // the words that were hidden
  return (key, how, back = false, cover = '') => {
    if (key !== last.key) {
      const either = (c) => cover === c || was === c;
      const alone = cover === 'blank' || (was === 'blank' && key !== hidden);
      if (cover === 'blank' && last.key) hidden = last.key;
      last = { key, n: last.n + 1, how: either('black') ? null : how && either('blank') ? { ...how, kind: 'fade' } : how, back, alone };
    }
    was = cover;
    return last;
  };
}

const moving = new WeakSet(); // the elements that are coming or going, of every kind below
const gone = new WeakSet(); // of those, the ones that go

/** Ends what still moves in this parent: those that come are in their place, the others are gone. */
export function settle(parent) {
  for (const el of parent?.children ?? []) {
    if (!moving.has(el)) continue;
    if (gone.has(el)) el.style.visibility = 'hidden';
    for (const a of el.getAnimations()) a.finish();
  }
}

/** `node` comes or goes; at once: then nothing before it may go on moving over or under it. */
function starts(node, how, goes) {
  if (!how) settle(node.parentNode);
  moving.add(node);
  if (goes) gone.add(node);
}

const coming = new WeakMap(); // element -> how it is coming in

/** Svelte transitions, with { how: slideTransition(), back }. */
export function enter(node, { how, back, alone = false }) {
  starts(node, how, false);
  if (alone) thin(node.parentNode, 'slide', 0);
  if (!how) return { duration: 0 };
  const off = offStage(how, false, back);
  coming.set(node, { how, off, since: performance.now() });
  node.addEventListener('introend', () => coming.delete(node), { once: true });
  return { duration: how.ms, easing: easingOf(how), css: (t) => css(between(how, off, HOME, t), how.kind === 'wipe') };
}

const MOST_LEAVING = 2;
const leaving = new WeakMap(); // the slide's parent -> { slide, or the class of what fades: what leaves it, the last one last }

/** `node` leaves too. */
function goes(node, kind) {
  const all = leaving.get(node.parentNode) ?? {};
  leaving.set(node.parentNode, { ...all, [kind]: [...(all[kind] ?? []), node] });
}
/** Only the last `most` that leave are still seen. */
function thin(parent, kind, most) {
  const all = leaving.get(parent);
  if (!all?.[kind]) return;
  const here = all[kind].filter((el) => el.isConnected);
  for (const el of here.splice(0, here.length - most)) el.style.visibility = 'hidden';
  all[kind] = here;
}

/** Words that were hidden are over: what still goes of them isn't seen beside the ones that come. */
export function clear(parent, className) {
  for (const el of parent?.children ?? []) if (gone.has(el) && el.classList.contains(className)) el.style.visibility = 'hidden';
}

export function leave(node, { how, back, alone = false, picture = false }) {
  starts(node, how, true);
  if (!how) return { duration: 0 };
  // Somebody presses Next faster than the slides go: an old computer can't move them all.
  goes(node, 'slide');
  thin(node.parentNode, 'slide', alone ? 1 : MOST_LEAVING);
  const off = offStage(how, true, back);
  // From where it is: with quick presses it may still be on its way in.
  const c = coming.get(node);
  const at = c ? between(c.how, c.off, HOME, easingOf(c.how)(Math.min(1, (performance.now() - c.since) / c.how.ms))) : HOME;
  // A picture stays under the one that fades in over it, so that the screen doesn't darken between.
  const p = picture && how.kind === 'fade' ? (t) => Math.min(1, t / 0.4) : (t) => t;
  return { duration: how.ms, easing: easingOf(how), css: (t) => css(between(how, off, at, p(t)), how.kind === 'wipe' || c?.how.kind === 'wipe') };
}

/** Backgrounds and the footer only fade: the background over the last one, which stays until then. */
export function fade(node, { how, alone = false }, { direction } = {}) {
  starts(node, how, direction === 'out');
  // One footer goes while the next one comes, never two.
  if (how && direction === 'out') goes(node, node.className);
  if (how) thin(node.parentNode, node.className, direction === 'out' ? 1 : alone ? 0 : 1);
  return how ? { duration: how.ms, css: (t) => `opacity: ${t}` } : { duration: 0 };
}
export function stay(node, { how }) {
  starts(node, how, true);
  // (Two videos at once are too much for an old computer.)
  node.querySelector('video')?.pause();
  return how ? { duration: how.ms, css: () => 'opacity: 1' } : { duration: 0 };
}
