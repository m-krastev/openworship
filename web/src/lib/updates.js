// A new version of OpenWorship (src/updates.rs): the release notes as plain lines in the
// console's language, and the page the new version is downloaded from.

/** Ours, and always this one: no address from GitHub's answer is ever opened. */
export const downloadPage = (lang) => `https://openworship.hopeforthebalkans.org/?lang=${lang === 'bg' ? 'bg' : 'en'}`;

const HEADING = /^#{1,6}\s+(.*?)\s*#*$/;
const LANGUAGE = { bg: /^(български|bulgarian)/i, en: /^(english|английски)/i };

/** One line without its Markdown marks. What is left is shown as text, never as HTML. */
function plain(line) {
  return line
    .replace(/^\s*(?:[-*+]|\d+[.)])\s+/, '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\*\*|__|`/g, '')
    .trim();
}

/**
 * The first `max` lines of the release notes in this language. The notes have a "## Български" part
 * and a "## English" part; without the one asked for, the other is better than nothing, and notes
 * without such headings are taken as they are.
 */
export function noteLines(notes, lang, max = 3) {
  const parts = { bg: [], en: [], none: [] };
  let part = 'none';
  for (const raw of String(notes ?? '').split(/\r?\n/)) {
    const heading = HEADING.exec(raw.trim())?.[1];
    if (heading != null) {
      part = Object.keys(LANGUAGE).find((l) => LANGUAGE[l].test(heading)) ?? part;
      continue;
    }
    const line = plain(raw);
    if (line && !/^full changelog\b/i.test(line)) parts[part].push(line);
  }
  const other = lang === 'bg' ? 'en' : 'bg';
  const found = [parts[lang === 'bg' ? 'bg' : 'en'], parts[other], parts.none].find((p) => p.length) ?? [];
  return found.slice(0, max);
}

/** The sentence for a check that failed (the server answers with a code). */
export function failureKey(message) {
  return ['offline', 'slow', 'rate_limited'].includes(message) ? `up_err_${message}` : 'up_err_bad_answer';
}
