// The formatting buttons over a text field: OpenLP's tags ({st}…{/st}) put around the selected words,
// or taken away again. A tag never reaches over two slides or two verses, and never cuts a chord or
// another tag in two.
import { BUILTIN_OPENLP_TAGS } from './formatTags.js';
import { isChord } from './chords.js';

const SPLIT = /\[---\]|\[--\}\{--\]/g;

const builtIn = (tag) => BUILTIN_OPENLP_TAGS.find((x) => x.start_tag === `{${tag}}`);
export const BOLD = builtIn('st');
export const ITALIC = builtIn('it');
export const UNDERLINE = builtIn('u');
export const SUPERSCRIPT = builtIn('su');
export const SUBSCRIPT = builtIn('sb');
export const UPPERCASE = builtIn('uc');
/** Only one colour at a time. */
export const COLOURS = ['y', 'o', 'r', 'pk', 'pp', 'bl', 'g', 'w', 'b'].map(builtIn);

/** The tags that open and close: OpenLP's own and the operator's (Settings > Themes and media). */
export const allTags = (custom = []) =>
  [...BUILTIN_OPENLP_TAGS, ...(custom ?? [])].filter((x, i, all) => x?.start_tag && x.end_tag && all.findIndex((o) => o?.start_tag === x.start_tag) === i);

/** The text in pieces: { from, to, tag, open } for a tag, { from, to, chord } for a chord, else letters. */
function piecesOf(text, tags) {
  const marks = tags.flatMap((tag) => [[tag.start_tag, tag, true], [tag.end_tag, tag, false]]).sort((a, b) => b[0].length - a[0].length);
  const out = [];
  for (let i = 0; i < text.length; ) {
    const mark = marks.find(([s]) => text.startsWith(s, i));
    const chord = !mark && text[i] === '[' ? /^\[([^\]\n]*)\]/.exec(text.slice(i, i + 60)) : null;
    const length = mark?.[0].length ?? (chord && isChord(chord[1]) ? chord[0].length : 1);
    out.push({ from: i, to: i + length, ...(mark ? { tag: mark[1], open: mark[2] } : length > 1 ? { chord: true } : {}) });
    i += length;
  }
  return out;
}

/** The stretches of text that tags stay inside of: [from, to] without the lines that end one. */
function stretches(text, isEnd) {
  const ends = [];
  let at = 0;
  text.split('\n').forEach((line, n) => {
    if (isEnd?.(line, n)) ends.push([at, at + line.length]);
    // (A split can stand at the end of a line too.)
    else for (const m of line.matchAll(SPLIT)) ends.push([at + m.index, at + m.index + m[0].length]);
    at += line.length + 1;
  });
  const out = [];
  let from = 0;
  for (const [a, b] of ends) {
    if (a > from) out.push([from, text[a - 1] === '\n' ? a - 1 : a]);
    from = b + (text[b] === '\n' ? 1 : 0);
    if (b === text.length) from = b + 1;
  }
  if (from <= text.length) out.push([from, text.length]);
  return out;
}

/** The tags that are on at `at`, the outermost first, in the stretch that begins at `from`. */
function openAt(pieces, from, at) {
  const on = [];
  for (const p of pieces) {
    if (p.from < from || !p.tag) continue;
    if (p.to > at) break;
    if (p.open) on.push(p.tag);
    else if (on.includes(p.tag)) on.splice(on.lastIndexOf(p.tag), 1);
  }
  return on;
}

/**
 * The text in two at `at`, for a new slide or verse to begin there: { left, right }. What is on there
 * ends with the words before and begins again with those after; a chord or a tag is not cut in two.
 */
export function breakText(text, at, { tags = allTags(), isEnd = null } = {}) {
  const pieces = piecesOf(text, tags);
  const cut = pieces.find((p) => p.to - p.from > 1 && p.from < at && at < p.to);
  if (cut) at = cut.tag && !cut.open ? cut.to : cut.from;
  const run = stretches(text, isEnd).find(([from, to]) => from <= at && at <= to);
  let left = text.slice(0, at);
  let right = text.slice(at);
  for (const tag of run ? openAt(pieces, run[0], at).toReversed() : []) {
    const before = left.trimEnd();
    left = (before.endsWith(tag.start_tag) ? before.slice(0, -tag.start_tag.length) : before + tag.end_tag) + left.slice(before.length);
    const after = right.trimStart();
    const space = right.slice(0, right.length - after.length);
    if (after.startsWith(tag.end_tag)) right = space + after.slice(tag.end_tag.length);
    else if (after) right = space + tag.start_tag + after;
  }
  return { left, right };
}

/**
 * Put `tag` around the selected words, or take it away when they all have it; `tag` null takes every
 * tag away. `without`: tags that go when this one comes (the other colours). `isEnd(line, number)`:
 * lines that no tag may reach over (a heading, the empty line between two custom slides).
 * Returns { text, start, end } with the same words selected.
 */
export function formatText(text, start, end, tag, { tags = allTags(), without = [], isEnd = null } = {}) {
  const pieces = piecesOf(text, tags);
  // A cut chord or tag is taken whole.
  for (const p of pieces) {
    if (p.to - p.from < 2) continue;
    if (start > p.from && start < p.to) start = p.from;
    if (end > p.from && end < p.to) end = p.to;
  }
  if (start > end) end = start;
  const caret = start === end;
  const runs = stretches(text, isEnd)
    .map(([from, to]) => {
      let a = Math.max(from, start);
      let b = Math.min(to, end);
      if (caret) return a === start && b === start ? { from, to, a, b } : null;
      while (a < b && /\s/.test(text[a])) a += 1;
      while (b > a && /\s/.test(text[b - 1])) b -= 1;
      return a < b ? { from, to, a, b } : null;
    })
    .filter(Boolean);
  // The cursor on an empty line, before anything is typed there.
  if (!runs.length && caret && /(^|\n)[ \t]*$/.test(text.slice(0, start)) && /^[ \t]*(\n|$)/.test(text.slice(start))) runs.push({ from: start, to: start, a: start, b: start });
  if (!runs.length) return { text, start, end };

  const inside = (run) => pieces.filter((p) => p.from >= run.a && p.to <= run.b);
  const has = (run) => {
    let on = openAt(pieces, run.from, run.a).filter((x) => x === tag).length;
    if (caret) return on > 0;
    for (const p of inside(run)) {
      if (p.tag === tag) on = Math.max(0, on + (p.open ? 1 : -1));
      else if (!p.tag && !p.chord && !on && /\S/.test(text[p.from])) return false;
    }
    return true;
  };
  const add = !!tag && !runs.every(has);

  let out = '';
  let done = 0;
  let from = null;
  let to = 0;
  for (const run of runs) {
    const gone = tag ? [tag, ...without] : tags;
    const before = openAt(pieces, run.from, run.a);
    const after = openAt(pieces, run.from, run.b);
    out += text.slice(done, run.a);
    // Everything that goes is closed before the words and opened again after them; so are the tags
    // that lie inside one that goes, or the ends would cross.
    const cut = before.findIndex((x) => gone.includes(x));
    const closed = cut < 0 ? [] : before.slice(cut);
    const stay = closed.filter((x) => !gone.includes(x));
    out += closed.toReversed().map((x) => x.end_tag).join('') + stay.map((x) => x.start_tag).join('');
    if (add && caret) out += tag.start_tag;
    from ??= out.length;
    // The words, with `tag` around each piece between tags that open or close across its ends.
    const parts = inside(run).filter((p) => !p.tag || !gone.includes(p.tag));
    const whole = new Set();
    const stack = [];
    for (const p of parts) {
      if (!p.tag) continue;
      if (p.open) stack.push(p);
      else if (stack.at(-1)?.tag === p.tag) whole.add(stack.pop()).add(p);
    }
    let words = '';
    const flush = () => {
      const [, lead, body, tail] = /^(\s*)([\s\S]*?)(\s*)$/.exec(words);
      out += lead + (add && body ? tag.start_tag + body + tag.end_tag : body) + tail;
      words = '';
    };
    for (const p of parts) {
      if (p.tag && !whole.has(p)) {
        flush();
        out += text.slice(p.from, p.to);
      } else words += text.slice(p.from, p.to);
    }
    flush();
    to = out.length;
    if (add && caret) out += tag.end_tag;
    const cutAfter = after.findIndex((x) => gone.includes(x));
    const again = cutAfter < 0 ? [] : after.slice(cutAfter);
    out += again.filter((x) => !gone.includes(x)).toReversed().map((x) => x.end_tag).join('') + again.map((x) => x.start_tag).join('');
    done = run.b;
  }
  out += text.slice(done);

  // Pairs that hold nothing any more.
  if (!(add && caret)) {
    const marks = tags.flatMap((x) => [x.start_tag, x.end_tag]);
    for (let again = true; again; ) {
      again = false;
      let first = from;
      for (let m; (m = marks.find((s) => out.endsWith(s, first))); ) first -= m.length;
      let last = to;
      for (let m; (m = marks.find((s) => out.startsWith(s, last))); ) last += m.length;
      for (const x of tags) {
        const pair = x.start_tag + x.end_tag;
        const at = out.indexOf(pair, first);
        if (at < 0 || at >= last) continue;
        out = out.slice(0, at) + out.slice(at + pair.length);
        const moved = (n) => (n <= at ? n : Math.max(at, n - pair.length));
        [from, to] = [moved(from), moved(to)];
        again = true;
      }
    }
  }
  return { text: out, start: from, end: to };
}

/** The smallest change from one text to another: { from, to, insert }. */
export function changeBetween(a, b) {
  let from = 0;
  while (from < a.length && from < b.length && a[from] === b[from]) from += 1;
  let tail = 0;
  while (tail < a.length - from && tail < b.length - from && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail += 1;
  return { from, to: a.length - tail, insert: b.slice(from, b.length - tail) };
}
