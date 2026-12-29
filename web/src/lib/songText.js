// A song's words as one text, with a heading over each part ("[Verse 1]"), for the song editor's Text
// view: to read, retype or paste a whole song. The song stays a list of verses; what isn't changed in
// the text comes back exactly as it was.
import { isChord } from './chords.js';

const TYPES = ['v', 'c', 'b', 'p', 'i', 'e', 'o'];

// What the parts of a song are called on lyrics pages and in hymnals. (The console's own names for
// them, in every language, are among these: songText.test.js.)
const WORDS = {
  v: 'verse vers verso stanza strophe couplet estrofa estrofe zwrotka strofa strofă куплет строфа стих',
  c: 'chorus refrain coro estribillo refrão refren ref припев рефрен',
  b: 'bridge pont puente ponte punte мост бридж',
  p: 'pre-chorus prechorus pré-refrain pre-refrain pre-coro precoro pré-refrão pre-refrão przedrefren pre-refren предприпев пред-припев',
  i: 'intro introduction introducción introdução einleitung wstęp introducere интро вступление въведение',
  e: 'ending end outro coda tag ende schluss final fin fim zakończenie încheiere край кода финал завършек концовка',
  o: 'other anderes otro autre inne outra altele друго другое interlude instrumental интерлюдия интерлюд инструментал'
};
const TYPE_OF = new Map(Object.entries(WORDS).flatMap(([type, words]) => words.split(' ').map((w) => [w, type])));

const typeOf = (word) => TYPE_OF.get(word.trim().toLowerCase().replace(/^(pre|pré|пред) /, '$1-'));

/** A line where a slide is split: the words before and after it belong to one verse. */
export const isSplitLine = (line) => /^\s*(\[---\]|\[--\}\{--\])\s*$/.test(line);

/** The line breaks of a text field, without the empty lines around the words. */
const plain = (text) => (text.trim() ? text : '').replace(/\r\n?/g, '\n').replace(/^(?:[ \t]*\n)+|(?:\n[ \t]*)+$/g, '');

/**
 * What a line says when it is a heading: { type, label, times } (`label` '' when it has no number),
 * else null. `isCode(type, label)`: whether "[C2]", which can also be a chord, is a part here.
 */
function readHeading(line, isCode = () => false) {
  let s = line.trim();
  if (!s || s.length > 40) return null;
  const openlp = /^---\[(.+?)(?::(\w*))?\]---$/.exec(s);
  if (openlp) {
    const type = typeOf(openlp[1]);
    return type ? { type, label: openlp[2] ?? '', times: 1 } : null;
  }
  // "Chorus x2", "[Chorus] (2x)"
  let times = 1;
  const once = () => {
    const again = /^(.*?)[\s,]+\(?(?:[x×х](\d)|(\d)[x×х])\)?(:?)$/i.exec(s);
    if (!again) return;
    s = again[1] + again[4];
    times = Number(again[2] ?? again[3]) || 1;
  };
  once();
  let sure = true;
  const brackets = /^(?:\[([^[\]]+)\]|\(([^()]+)\)):?$/.exec(s);
  if (brackets) {
    s = brackets[1] ?? brackets[2];
    const code = /^([vcbpieo])\s?(\d{0,2})$/i.exec(s.trim());
    if (code) {
      // [C], [B] and [E] are chords, and so are [C2] and [E7]; nobody writes a chord "C1".
      if (brackets[1] == null || (isChord(s.trim()) && code[2] !== '1' && !isCode(code[1].toLowerCase(), Number(code[2])))) return null;
      return { type: code[1].toLowerCase(), label: code[2], times };
    }
    once();
  } else {
    // "1." over a hymn's verse.
    const verse = /^(\d{1,2})[.)]$/.exec(s);
    if (verse) return { type: 'v', label: verse[1], times: 1 };
    sure = s.endsWith(':');
  }
  s = s.replace(/:$/, '').trim();
  const m = /^(\d{1,2})[.)]?\s+(\D+)$/.exec(s) ?? /^(\D+?)\s*[.#№]?\s*(\d{1,2}[a-zа-я]?)?$/i.exec(s);
  if (!m) return null;
  const first = /^\d/.test(m[1]);
  const type = typeOf(first ? m[2] : m[1]);
  const label = (first ? m[1] : m[2]) ?? '';
  // Without brackets or a colon, "Край" may well be words of the song; "Verse 2" and "Chorus" aren't.
  if (!type || (!sure && !label && type !== 'c')) return null;
  return { type, label, times };
}

const withoutChords = (text) => text.replace(/\[([^\]\n]*)\]/g, (tag, inside) => (isChord(inside) ? '' : tag));
const simply = (text) => text.replace(/\s*\n\s*/g, '\n').replace(/[^\S\n]+/g, ' ').trim().toLowerCase();

/** The same words: capitals and spaces don't count, nor chords that only one of them has. */
function sameWords(a, b) {
  const [x, y] = [simply(a), simply(b)];
  if (x === y) return true;
  const [p, q] = [simply(withoutChords(a)), simply(withoutChords(b))];
  return p === q && (p === x || q === y);
}

const stanzasOf = (lines) => {
  const out = [];
  let open = false;
  for (const line of lines) {
    // A split has the same verse on both sides, also with empty lines around it.
    const goesOn = open || isSplitLine(line) || (out.length && isSplitLine(out.at(-1).at(-1)));
    if (!line.trim()) open = false;
    else {
      if (goesOn && out.length) out.at(-1).push(line);
      else out.push([line]);
      open = true;
    }
  }
  return out;
};

const tagOf = (v) => `${v.verse_type}${v.label}`.toLowerCase();

export class SongText {
  #verses; // as the song has them, in the order of the text
  #own = new Map(); // a heading of ours -> its verse
  #words = new Set(); // the lines of the song's words, with the line before them
  #last = ['']; // the text as it was read last, in lines,
  #sung = new Set(); // and which of them are words that the song had: never a heading, whatever they look like
  #crlf;
  #twice; // what the song itself has twice: a verse, or its number
  /** The song as a text. */
  text = '';

  /** `name(type)`: what a kind of verse is called in the console's language. */
  constructor(verses, name) {
    this.name = name;
    this.#verses = verses;
    this.#crlf = verses.length > 0 && verses.some((v) => v.raw_text.includes('\r\n'));
    const seen = verses.map((v) => `${tagOf(v)}\n${plain(v.raw_text)}`.toLowerCase());
    const tags = verses.map(tagOf);
    this.#twice = new Set([...seen.filter((v, i) => seen.indexOf(v) < i), ...tags.filter((tag, i) => tags.indexOf(tag) < i).map((tag) => `${tag}\n`)]);
    // (A new song: nothing yet, and what is pasted into it finds its own headings.)
    if (verses.every((v) => !v.raw_text.trim()) && verses.length < 2) return;
    this.text = verses
      .map((v) => {
        const heading = this.heading(v.verse_type, v.label);
        this.#own.set(heading, v);
        let before = heading;
        const words = plain(v.raw_text);
        for (const line of words.split('\n')) {
          this.#words.add(`${before}\n${line}`);
          before = line;
        }
        return `${heading}\n${words}`;
      })
      .join('\n\n');
    this.#begin();
  }

  #begin = () => {
    this.#last = this.text.split('\n');
    this.#sung.clear();
    let line = 0;
    if (!this.text) return;
    for (const v of this.#verses) {
      const count = plain(v.raw_text).split('\n').length;
      for (let i = 1; i <= count; i++) this.#sung.add(line + i);
      line += count + 2;
    }
  };

  /** The text has changed: the song's own lines are those outside the change, wherever they are now. */
  #follow = (text, lines) => {
    if (text === this.text) return this.#begin();
    const was = this.#last;
    let head = 0;
    while (head < was.length && head < lines.length && was[head] === lines[head]) head += 1;
    let tail = 0;
    while (tail < was.length - head && tail < lines.length - head && was.at(-1 - tail) === lines.at(-1 - tail)) tail += 1;
    const by = lines.length - was.length;
    const now = new Set();
    for (const n of this.#sung) {
      if (n < head) now.add(n);
      else if (n >= was.length - tail) now.add(n + by);
      // (Formatting changes words in many lines at once, and moves none.)
      else if (!by && was[n] === lines[n]) now.add(n);
    }
    [this.#last, this.#sung] = [lines, now];
  };

  heading = (type, label) => `[${TYPES.includes(type) ? this.name(type) : type} ${label}]`;

  /** The headings of a text: a Map of line number -> { type, label, times }. */
  headings = (text) => {
    const lines = text.split(/\r\n|\r|\n/);
    this.#follow(text, lines);
    // "[C2]" is the second chorus where there is a "[C1]" before it, "[E7]" a chord: nothing counts to it.
    const codes = new Set(lines.flatMap((l, i) => (this.#sung.has(i) ? [] : (/^\s*\[([CEB]\d{1,2})\]\s*$/.exec(l)?.[1].toLowerCase() ?? []))));
    const spaced = lines.some((l, i) => i > 0 && !l.trim() && lines.slice(i).some((x) => x.trim()));
    const isCode = (i) => (type, n) => n > 0 && Array.from({ length: n - 1 }, (_, k) => `${type}${k + 1}`).every((c) => codes.has(c)) && (!spaced || !lines[i - 1]?.trim());
    const out = new Map();
    lines.forEach((line, i) => {
      if (this.#sung.has(i)) return;
      const own = this.#own.get(line.trim());
      // (Over a heading of ours there is an empty line.)
      if (this.#words.has(`${lines[i - 1] ?? ''}\n${line}`) && !(own && !lines[i - 1])) return;
      if (own) return out.set(i, { type: own.verse_type, label: own.label, times: 1, own: true });
      const h = readHeading(line, isCode(i));
      if (h) out.set(i, h);
    });
    return out;
  };

  /** The lines that no formatting reaches over: the headings, and the empty ones between two parts. */
  ends = (text) => {
    const lines = text.split(/\r\n|\r|\n/);
    const out = new Set(this.headings(text).keys());
    for (const { line } of this.read(text).at) for (let i = line - 1; i >= 0 && !lines[i].trim(); i--) out.add(i);
    return out;
  };

  /**
   * A text as { verses, order, at }: `order` the verse order ("v1 c1 v2 c1") when a part comes again
   * in it, else null; `at` the line where each verse begins, and where it comes again:
   * [{ tag, type, line }].
   */
  read = (text) => {
    const heads = this.headings(text);
    const lines = text.split(/\r\n|\r|\n/);
    // Each part: its heading if it has one, the line where it begins, and its lines.
    let parts = [{ head: null, line: 0, lines: [] }];
    lines.forEach((l, i) => {
      if (heads.has(i)) parts.push({ head: heads.get(i), line: i, lines: [] });
      else parts.at(-1).lines.push(l);
    });
    const all = [...heads.values()];
    // Where only the chorus has a heading, an empty line ends it; where every verse has one, empty
    // lines are part of the verse.
    if (!all.some((h) => h.own || h.type === 'v')) {
      let from = 0;
      const said = []; // the headings so far, with their words
      parts = parts.flatMap((p) => {
        const stanzas = stanzasOf(p.lines);
        const before = p.head ? said.filter((s) => s.type === p.head.type && (!p.head.label || s.label === p.head.label)) : [];
        const words = stanzas[0]?.join('\n') ?? '';
        // "Chorus:" alone, when its words were there before: what follows is the next verse. (Or its
        // words once more, under an empty line.)
        if (before.length && !p.lines[0]?.trim() && !before.some((s) => sameWords(s.words, words))) stanzas.unshift([]);
        else if (p.head) said.push({ ...p.head, words });
        const start = p.head ? p.line : 0;
        from = p.head ? p.line + 1 : 0;
        return (stanzas.length ? stanzas : [[]]).map((s, i) => {
          const at = s.length ? lines.indexOf(s[0], from) : start;
          from = at + s.length;
          return i === 0 && p.head ? { ...p, lines: s } : { head: null, line: at, lines: s };
        });
      });
    }
    for (const p of parts) p.text = plain(p.lines.join('\n'));
    parts = parts.filter((p) => p.head || p.text);

    // Nothing says what is what: the stanza that comes again is the chorus.
    if (!all.length) {
      const alike = [];
      for (const p of parts) {
        if (!p.text.includes('\n')) continue;
        const group = alike.find((g) => sameWords(g[0].text, p.text));
        if (group) group.push(p);
        else alike.push([p]);
      }
      const again = alike.filter((g) => g.length > 1).sort((a, b) => b.length - a.length);
      again.forEach((g, i) => g.forEach((p) => (p.head = { type: 'c', label: String(i + 1), times: 1 })));
    }

    const taken = {};
    for (const { head } of parts) if (head?.label) (taken[head.type] ??= new Set()).add(head.label);
    const free = (type) => {
      const set = (taken[type] ??= new Set());
      let n = 1;
      while (set.has(String(n))) n += 1;
      set.add(String(n));
      return String(n);
    };

    const verses = [];
    const order = [];
    const at = [];
    let comesAgain = false;
    const left = [...this.#verses];
    for (const { head, line, text: words } of parts) {
      const type = head?.type ?? 'v';
      const same = (v) => (!head || (v.verse_type === type && (!head.label || v.label === head.label))) && (!words || (!!v.raw_text.trim() && sameWords(v.raw_text, words)));
      // (A single line on its own can be sung by two verses; under a heading it is the same one.)
      const before = this.#twice.has(`${type}${head?.label}\n${words}`.toLowerCase()) || (!head && !words.includes('\n')) ? null : verses.findLast(same);
      if (before) {
        comesAgain = true;
        // The one with the chords is kept.
        if (withoutChords(words) !== words && withoutChords(before.raw_text) === before.raw_text) before.raw_text = this.#breaks(words, before);
        for (let i = 0; i < (head?.times ?? 1); i++) order.push(tagOf(before));
        at.push({ tag: tagOf(before), type, line });
        continue;
      }
      const label = head?.label || free(type);
      const mine = (v) => v.verse_type === type && v.label === label;
      let was = left.findIndex((v) => mine(v) && plain(v.raw_text) === words);
      const unchanged = was >= 0;
      if (!unchanged) was = left.findIndex(mine);
      const [old] = was >= 0 ? left.splice(was, 1) : [];
      const verse = unchanged ? { ...old } : { ...(old ?? {}), verse_type: type, label, raw_text: this.#breaks(words, old) };
      // A verse in two parts with one number is one step of the order.
      if (!verses.some(mine)) for (let i = 0; i < (head?.times ?? 1); i++) order.push(tagOf(verse));
      if ((head?.times ?? 1) > 1) comesAgain = true;
      verses.push(verse);
      at.push({ tag: tagOf(verse), type, line });
    }
    if (!verses.length) verses.push({ verse_type: 'v', label: '1', raw_text: '' });
    return { verses: text === this.text ? this.#verses : verses, order: comesAgain ? order.join(' ') : null, at };
  };

  /** Line breaks as this verse had them, or else as the song has. */
  #breaks = (words, was) => ((was?.raw_text.includes('\n') ? was.raw_text.includes('\r\n') : this.#crlf) ? words.replace(/\n/g, '\r\n') : words);
}

/**
 * Where a new heading goes: over the stanza with the cursor in it, or after that stanza when it has a
 * heading already. { at, insert, caret }: what to put into the text, and where the cursor goes then.
 */
export function placeHeading(text, caret, heading, hasHeading) {
  const lines = text.split('\n');
  let i = text.slice(0, caret).split('\n').length - 1;
  let first = i;
  while (first > 0 && lines[i].trim() && lines[first - 1].trim()) first -= 1;
  let before = '';
  let after = '\n';
  if (lines[i].trim() && !lines.slice(first, i + 1).some((_, k) => hasHeading(first + k))) i = first;
  else if (lines[i].trim()) {
    while (i < lines.length && lines[i].trim()) i += 1;
    if (i === lines.length) before = '\n\n';
    else after = '\n\n';
  }
  if (i > 0 && i < lines.length && lines[i - 1].trim()) before = '\n';
  const at = lines.slice(0, i).join('\n').length + (i > 0 && i < lines.length ? 1 : 0);
  const insert = before + heading + after;
  return { at, insert, caret: at + before.length + heading.length + 1 };
}

/** The same for the mark that always splits a slide in two (OpenLP's "[---]" does so only when the
    words don't fit): a line of its own at the cursor. */
export function placeSplit(text, caret) {
  const insert = `${caret > 0 && text[caret - 1] !== '\n' ? '\n' : ''}[--}{--]${text[caret] === '\n' ? '' : '\n'}`;
  return { at: caret, insert, caret: caret + insert.length + (text[caret] === '\n' ? 1 : 0) };
}
