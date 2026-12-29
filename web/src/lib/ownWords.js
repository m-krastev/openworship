// An item's words for one service (src/own_words.rs), when somebody else changed them while they were
// being edited here.

/**
 * Where slide `index` of `was` is among the item's slides `now` ([{ id, tag, raw_text }]), or -1: it was
 * left out, or it can't be told which one it is. Never "the nearest one": another verse would be
 * overwritten. `numbered`: custom slides, whose tags are only their places.
 */
export function whereNow(index, was, now, numbered = false) {
  const it = was[index];
  const find = (is) => now.findIndex(is);
  const exact = find((s) => s.id === it.id && s.raw_text === it.raw_text);
  if (exact >= 0) return exact;
  // The same words elsewhere, and of several (a chorus) the same one of them.
  const kind = (s) => numbered || s.tag === it.tag;
  const nth = (list, is) => {
    const there = list.flatMap((s, i) => (is(s) ? [i] : []));
    return there[was.slice(0, index).filter(is).length] ?? there.at(-1) ?? -1;
  };
  const words = nth(now, (s) => kind(s) && s.raw_text === it.raw_text);
  if (words >= 0) return words;
  // The other one changed its words: the same slide still, or the same verse of a song.
  const same = find((s) => s.id === it.id && kind(s));
  if (same >= 0) return same;
  const count = (list) => list.filter((s) => s.tag === it.tag).length;
  return !numbered && count(was) === count(now) ? nth(now, (s) => s.tag === it.tag) : -1;
}

/**
 * The slides [{ from, text }] to save into the item as it is now (`now`): what was typed here, and what
 * the other one changed elsewhere. `was`: the slides when they were opened. Null when a slide that was
 * changed here is no longer there.
 */
export function intoOther(was, slides, now, numbered = false) {
  const placed = slides.map((s) => ({ at: whereNow(s.from, was, now, numbered), had: was[s.from].raw_text, ...s }));
  const typed = placed.filter((s) => s.text !== s.had);
  // (A chorus that is there once less now has its new words in the others.)
  const done = (s) => typed.some((o) => o.at >= 0 && o.had === s.had && o.text === s.text);
  if (typed.some((s) => s.at < 0 && !done(s))) return null;
  const there = placed.filter((s) => s.at >= 0);
  // In the same order as before: the other one's order stays.
  if (slides.length === was.length && slides.every((s, i) => s.from === i)) {
    const mine = new Map(there.filter((s) => s.text !== s.had).map((s) => [s.at, s.text]));
    return now.map((s, i) => ({ from: i, text: mine.get(i) ?? s.raw_text }));
  }
  return there.length ? there.map((s) => ({ from: s.at, text: s.text !== s.had ? s.text : now[s.at].raw_text })) : null;
}
