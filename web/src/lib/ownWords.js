// An item's words for one service (src/own_words.rs), when somebody else changed them while they were
// being edited here.

/** Where the slide at `index` is among other slides of the item: the same tag, and of several (a
    chorus) the same one of them; as own_words::same_verse. */
export function sameVerse(index, tags, now) {
  const tag = tags[index];
  const which = tags.slice(0, index).filter((x) => x === tag).length;
  const there = now.flatMap((x, i) => (x === tag ? [i] : []));
  return there[which] ?? there.at(-1) ?? Math.min(index, now.length - 1);
}

/**
 * The slides [{ from, text }] to save into the item as it is now (`now`): what was typed here, and what
 * the other one changed elsewhere. `had` and `tags` are those of the slides when they were opened.
 */
export function intoOther({ had, tags }, slides, now) {
  const place = (from) => sameVerse(from, tags, now.map((s) => s.tag));
  const typed = (s) => s.text !== had[s.from];
  // In the same order as before: the other one's order stays.
  if (slides.length === had.length && slides.every((s, i) => s.from === i)) {
    const mine = new Map(slides.filter(typed).map((s) => [place(s.from), s.text]));
    return now.map((s, i) => ({ from: i, text: mine.get(i) ?? s.raw_text }));
  }
  return slides.map((s) => ({ from: place(s.from), text: typed(s) ? s.text : now[place(s.from)].raw_text }));
}
