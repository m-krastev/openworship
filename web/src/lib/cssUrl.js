/**
 * A CSS `url("…")` for any address: quotes, backslashes and line breaks in it can't end the
 * string early or add CSS of their own (an inline style is still CSS).
 */
export function cssUrl(address) {
  const s = String(address ?? '')
    .replace(/[\\"]/g, (c) => `\\${c}`)
    .replace(/[\n\r\f]/g, (c) => encodeURIComponent(c));
  return `url("${s}")`;
}
