// What a song's verse order ("v1 c1 v2 c1") puts on the screen, as the server reads it (build_song_slides
// in src/xml.rs): each entry is every verse with that number, or without a number every verse of that
// kind. Nothing in it that the song has: all the verses, as they stand.
const tagOf = (v) => `${v.verse_type}${v.label}`.toLowerCase();
const hasWords = (v) => !!v.raw_text.trim();
const isIt = (entry, v) => entry === tagOf(v) || (entry.length === 1 && v.verse_type.toLowerCase()[0] === entry);

/** { shown, left }: the parts in the order they are shown, [{ tag, type }], and the tags of those that
    have words and are never shown. */
export function orderOf(order, verses) {
  const parts = [];
  for (const v of verses) {
    const same = parts.find((p) => p.tag === tagOf(v));
    if (same) same.words ||= hasWords(v);
    else parts.push({ tag: tagOf(v), type: v.verse_type, words: hasWords(v), verse: v });
  }
  const entries = order.toLowerCase().split(/\s+/).filter(Boolean);
  const list = entries.flatMap((e) => parts.filter((p) => isIt(e, p.verse)));
  if (!list.length) return { shown: verses.filter(hasWords).map((v) => ({ tag: tagOf(v), type: v.verse_type })), left: [] };
  return {
    shown: list.filter((p) => p.words).map(({ tag, type }) => ({ tag, type })),
    left: parts.filter((p) => p.words && !list.includes(p)).map((p) => p.tag)
  };
}

/** The order with the part `tag` in it: before the part that follows it in the song, or at the end. */
export function withPart(order, verses, tag) {
  const entries = order.split(/\s+/).filter(Boolean);
  const after = verses.slice(verses.findLastIndex((v) => tagOf(v) === tag) + 1);
  const next = after.map((v) => entries.findIndex((e) => isIt(e.toLowerCase(), v))).find((i) => i >= 0);
  entries.splice(next ?? entries.length, 0, tag);
  return entries.join(' ');
}
