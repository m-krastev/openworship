/**
 * Exact OpenLP FormattingTags parser (matching openlp/core/lib/formattingtags.py)
 * + support for user-defined custom tags stored in persistent settings.
 */
export const BUILTIN_OPENLP_TAGS = [
  { desc: 'Red', start_tag: '{r}', end_tag: '{/r}', start_html: '<span style="color: red; -webkit-text-fill-color: red">', end_html: '</span>' },
  { desc: 'Black', start_tag: '{b}', end_tag: '{/b}', start_html: '<span style="color: black; -webkit-text-fill-color: black">', end_html: '</span>' },
  { desc: 'Blue', start_tag: '{bl}', end_tag: '{/bl}', start_html: '<span style="color: blue; -webkit-text-fill-color: blue">', end_html: '</span>' },
  { desc: 'Yellow', start_tag: '{y}', end_tag: '{/y}', start_html: '<span style="color: yellow; -webkit-text-fill-color: yellow">', end_html: '</span>' },
  { desc: 'Green', start_tag: '{g}', end_tag: '{/g}', start_html: '<span style="color: green; -webkit-text-fill-color: green">', end_html: '</span>' },
  { desc: 'Pink', start_tag: '{pk}', end_tag: '{/pk}', start_html: '<span style="color: #FFC0CB; -webkit-text-fill-color: #FFC0CB">', end_html: '</span>' },
  { desc: 'Orange', start_tag: '{o}', end_tag: '{/o}', start_html: '<span style="color: #FFA500; -webkit-text-fill-color: #FFA500">', end_html: '</span>' },
  { desc: 'Purple', start_tag: '{pp}', end_tag: '{/pp}', start_html: '<span style="color: #800080; -webkit-text-fill-color: #800080">', end_html: '</span>' },
  { desc: 'White', start_tag: '{w}', end_tag: '{/w}', start_html: '<span style="color: white; -webkit-text-fill-color: white">', end_html: '</span>' },
  { desc: 'Superscript', start_tag: '{su}', end_tag: '{/su}', start_html: '<sup>', end_html: '</sup>' },
  { desc: 'Subscript', start_tag: '{sb}', end_tag: '{/sb}', start_html: '<sub>', end_html: '</sub>' },
  { desc: 'Paragraph', start_tag: '{p}', end_tag: '{/p}', start_html: '<p style="margin:0">', end_html: '</p>' },
  { desc: 'Bold', start_tag: '{st}', end_tag: '{/st}', start_html: '<strong>', end_html: '</strong>' },
  { desc: 'Italics', start_tag: '{it}', end_tag: '{/it}', start_html: '<em>', end_html: '</em>' },
  { desc: 'Underline', start_tag: '{u}', end_tag: '{/u}', start_html: '<span style="text-decoration: underline;">', end_html: '</span>' },
  { desc: 'UpperCase', start_tag: '{uc}', end_tag: '{/uc}', start_html: '<span style="text-transform: uppercase;">', end_html: '</span>' }
];

function escapeHtml(s) {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

// OpenLP's formatting tags are HTML by design (Settings > Formatting Tags: "Start HTML" /
// "End HTML"), and the slide is drawn with {@html}. Custom tags come from the settings, which
// any console on the network can change, so their HTML is cut down to text formatting:
// these elements, with only style and class attributes. That covers OpenLP's own tags and
// the usual custom ones (colours, sizes, highlights); everything else is shown as text.
const ALLOWED_ELEMENTS = new Set(['span', 'strong', 'em', 'b', 'i', 'u', 's', 'sup', 'sub', 'small', 'br', 'p']);
const VOID_ELEMENTS = new Set(['br']);
const ALLOWED_ATTRIBUTES = new Set(['style', 'class']);
// No resource loading or legacy script hooks from CSS; backslashes could spell those in escapes.
const UNSAFE_STYLE = /url\s*\(|image-set\s*\(|expression\s*\(|javascript:|@import|behavior\s*:|-moz-binding|[\\<>]/i;

/** One tag's start or end HTML, reduced to the allowed formatting markup. */
export function sanitizeTagHtml(html) {
  if (!html) return '';
  let out = '';
  for (const [tok] of String(html).matchAll(/<[^<>]*>|[^<]+|</g)) {
    const m = tok.length > 1 && tok[0] === '<' ? /^<\s*(\/?)\s*([a-zA-Z][a-zA-Z0-9]*)([\s\S]*?)\/?\s*>$/.exec(tok) : null;
    const name = m?.[2].toLowerCase();
    if (!m || !ALLOWED_ELEMENTS.has(name)) {
      out += escapeHtml(tok);
      continue;
    }
    if (m[1]) {
      if (!VOID_ELEMENTS.has(name)) out += `</${name}>`;
      continue;
    }
    let attrs = '';
    for (const a of m[3].matchAll(/([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g)) {
      const attr = a[1].toLowerCase();
      const value = a[2] ?? a[3] ?? a[4] ?? '';
      if (!ALLOWED_ATTRIBUTES.has(attr) || (attr === 'style' && UNSAFE_STYLE.test(value))) continue;
      attrs += ` ${attr}="${escapeHtml(value)}"`;
    }
    out += `<${name}${attrs}>`;
  }
  return out;
}

// Tag string -> HTML, per custom tag list (the settings object is replaced, not changed, when
// the settings are saved).
const substitutionCache = new WeakMap();
const NO_CUSTOM_TAGS = [];

function substitutions(customTags) {
  const key = Array.isArray(customTags) ? customTags : NO_CUSTOM_TAGS;
  let subs = substitutionCache.get(key);
  if (subs) return subs;
  const map = new Map();
  // OpenLP replaces the tags in this order, so the first definition of a tag string wins.
  for (const t of [...BUILTIN_OPENLP_TAGS, ...key]) {
    if (t?.start_tag && !map.has(t.start_tag)) map.set(t.start_tag, sanitizeTagHtml(t.start_html || ''));
    if (t?.end_tag && !map.has(t.end_tag)) map.set(t.end_tag, sanitizeTagHtml(t.end_html || ''));
  }
  if (!map.has('{br}')) map.set('{br}', '<br>');
  // Longest first, so "{bl}" isn't read as a shorter tag that starts the same way.
  const keys = [...map.keys()].sort((a, b) => b.length - a.length);
  subs = { map, keys, first: new Set(keys.map((k) => k[0])) };
  substitutionCache.set(key, subs);
  return subs;
}

/**
 * Slide text as HTML: the text escaped, formatting tags replaced by their (sanitized) HTML.
 * One pass over the text, so a tag's HTML is never read again as text by another tag.
 */
export function renderOpenLpTags(text, customTags = []) {
  if (!text) return '';
  const { map, keys, first } = substitutions(customTags);
  let html = '';
  let plain = '';
  for (let i = 0; i < text.length; ) {
    const c = text[i];
    const tag = first.has(c) ? keys.find((k) => text.startsWith(k, i)) : undefined;
    if (tag !== undefined) {
      html += escapeHtml(plain) + map.get(tag);
      plain = '';
      i += tag.length;
    } else if (c === '\n') {
      html += escapeHtml(plain) + '<br>';
      plain = '';
      i += 1;
    } else {
      plain += c;
      i += 1;
    }
  }
  return html + escapeHtml(plain);
}

/**
 * Slide text without formatting tags, for plain-text places (slide lists, grid cards, stage
 * "next", phone, duplicate search). `{br}` is a line break, as in OpenLP's clean_tags() and in
 * the print and OBS text (printService.js, obs.js).
 */
export function stripOpenLpTags(text, customTags = []) {
  if (!text) return '';
  let out = text
    .replace(/\{br\}/gi, '\n')
    .replace(/\{\/?(r|b|bl|y|g|pk|o|pp|w|su|sb|p|st|it|u|uc|preview)\}/gi, '');
  for (const t of customTags || []) {
    if (t.start_tag) out = out.split(t.start_tag).join('');
    if (t.end_tag) out = out.split(t.end_tag).join('');
  }
  return out;
}
