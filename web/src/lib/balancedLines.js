// "Even out wrapped lines" (Settings > General > Display text, off by default): the slide text
// gets CSS `text-wrap: balance`, so a line too long for the screen wraps into two even halves
// instead of leaving one word alone on the next line. Chromium 114+ (Edge on Windows 10 is
// evergreen Chromium); older engines ignore it and wrap as before.
//
// Chromium balances a block of at most a few lines, and only as a whole. A slide is several
// lines with explicit breaks, so each written line becomes its own block (a div): every line
// is balanced on its own and the explicit breaks stay exactly where they were. Formatting
// tags that run across a line break ({y}...{/y} over two lines) are closed at the end of the
// line and opened again on the next, so every line is well-formed HTML.
import { BUILTIN_OPENLP_TAGS, renderOpenLpTags } from './formatTags.js';

/** start tag -> end tag, and the set of end tags, for these custom tags (first definition wins). */
function tagPairs(customTags) {
  const pairs = new Map();
  for (const t of [...BUILTIN_OPENLP_TAGS, ...(Array.isArray(customTags) ? customTags : [])]) {
    if (t?.start_tag && t?.end_tag && !pairs.has(t.start_tag)) pairs.set(t.start_tag, t.end_tag);
  }
  const ends = new Set(pairs.values());
  // Longest first, as renderOpenLpTags reads them ("{bl}" before "{b}").
  const keys = [...new Set([...pairs.keys(), ...ends])].sort((a, b) => b.length - a.length);
  return { pairs, ends, keys, first: new Set(keys.map((k) => k[0])) };
}

/**
 * The slide's written lines, each as tag text that opens and closes its own tags.
 * `{br}` is a line break too, as in OpenLP.
 */
export function splitTaggedLines(text, customTags = []) {
  if (!text) return [];
  text = text.replace(/\r\n?/g, '\n'); // Windows line ends are one break, not two
  const { pairs, ends, keys, first } = tagPairs(customTags);
  const lines = [];
  const open = []; // start tags open at this point, outermost first
  let current = '';
  let prefix = '';
  let visible = false; // the current line has text, not only tags
  let lastVisible = false;
  const finish = () => {
    const closing = [...open].reverse().map((s) => pairs.get(s)).join('');
    lines.push(prefix + current + closing);
    prefix = open.join('');
    current = '';
    lastVisible = visible;
    visible = false;
  };
  for (let i = 0; i < text.length; ) {
    if (text[i] === '\n') {
      finish();
      i += 1;
      continue;
    }
    if (text.startsWith('{br}', i)) {
      finish();
      i += 4;
      continue;
    }
    const tag = first.has(text[i]) ? keys.find((k) => text.startsWith(k, i)) : undefined;
    if (tag !== undefined) {
      if (pairs.has(tag) && !ends.has(tag)) {
        open.push(tag);
      } else if (ends.has(tag)) {
        const at = open.findLastIndex((s) => pairs.get(s) === tag);
        if (at >= 0) open.splice(at, 1);
      }
      current += tag;
      i += tag.length;
      continue;
    }
    current += text[i];
    visible = true;
    i += 1;
  }
  finish();
  // A break at the very end shows no extra line in the browser either, also when
  // only closing tags follow it ("{y}hello\n{/y}").
  if (lines.length > 1 && !lastVisible) lines.pop();
  return lines;
}

/** Slide text as one div per written line (see above), for the balanced layout. */
export function renderBalancedLines(text, customTags = []) {
  return splitTaggedLines(text, customTags)
    .map((line) => {
      const html = renderOpenLpTags(line, customTags);
      // An empty line keeps its height, like the <br><br> it replaces.
      const empty = !html.replace(/<[^>]*>/g, '').trim();
      return `<div class="ow-line">${empty ? `${html}<br>` : html}</div>`;
    })
    .join('');
}
