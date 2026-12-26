// What a language file must keep to (scripts/check-locales.mjs and locales.test.js).

/** Forms a language may have for some numbers, besides the text itself (trCount in i18n.js). */
export const PLURAL = /__(one|few|many)$/;

/** Short texts sit on buttons, tabs and in columns made for the English and Bulgarian ones. */
const SHORT = 30;

const holes = (s) => (s.match(/\{\w+\}|<>|\/(?:stage|obs|openworship)\b/g) ?? []).sort().join(' ');

/** @returns {{ missing: string[], unused: string[], wrong: string[], long: string[] }} */
export function checkLocale({ en, bg }, dict) {
  const unused = [];
  const wrong = [];
  const long = [];
  for (const [key, text] of Object.entries(dict)) {
    const source = en[key.replace(PLURAL, '')];
    if (source === undefined) {
      unused.push(key);
    } else if (typeof text !== 'string' || !text.trim()) {
      wrong.push(`${key}: empty`);
    } else {
      if (holes(text) !== holes(source)) wrong.push(`${key}: has "${holes(text)}", needs "${holes(source)}"`);
      const room = Math.max(source.length, bg[key]?.length ?? 0);
      if (room <= SHORT && text.length > room * 1.15 + 2) long.push(`${key} (${text.length} > ${room}): ${text}`);
    }
  }
  return { missing: Object.keys(en).filter((k) => !(k in dict)), unused, wrong, long };
}
