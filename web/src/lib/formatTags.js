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

export function renderOpenLpTags(text, customTags = []) {
  if (!text) return '';
  let html = escapeHtml(text);
  const allTags = [...BUILTIN_OPENLP_TAGS, ...(customTags || [])];
  for (const t of allTags) {
    if (t.start_tag && html.includes(t.start_tag)) {
      html = html.split(t.start_tag).join(t.start_html || '');
    }
    if (t.end_tag && html.includes(t.end_tag)) {
      html = html.split(t.end_tag).join(t.end_html || '');
    }
  }
  html = html.split('{br}').join('<br>');
  html = html.replace(/\n/g, '<br>');
  return html;
}

export function stripOpenLpTags(text, customTags = []) {
  if (!text) return '';
  let out = text.replace(/\{\/?(r|b|bl|y|g|pk|o|pp|w|su|sb|p|st|it|u|uc|br|preview)\}/gi, '');
  for (const t of customTags || []) {
    if (t.start_tag) out = out.split(t.start_tag).join('');
    if (t.end_tag) out = out.split(t.end_tag).join('');
  }
  return out;
}
