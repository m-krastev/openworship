/** "Йоан 3:16", "1 Кор 13", "1. Kor 13,4", "1-е Коринфянам 13:4": a book's name followed by a chapter.
    Anything else typed into the Bible search is words to look for. */
export function looksLikeReference(q) {
  return /\S\s*\d+/.test(q) && /^\s*(\d\s*[.-]?\s*)?\p{L}/u.test(q);
}
