/**
 * Exact OpenLP FormattingTags parser (matching openlp/core/lib/formattingtags.py).
 * Escapes raw HTML first so user/song text is always safe, then expands OpenLP {tag}...{/tag} pairs.
 */
const OPENLP_TAGS = [
  ['{r}', '<span style="color: red; -webkit-text-fill-color: red">', '{/r}', '</span>'],
  ['{b}', '<span style="color: black; -webkit-text-fill-color: black">', '{/b}', '</span>'],
  ['{bl}', '<span style="color: blue; -webkit-text-fill-color: blue">', '{/bl}', '</span>'],
  ['{y}', '<span style="color: yellow; -webkit-text-fill-color: yellow">', '{/y}', '</span>'],
  ['{g}', '<span style="color: green; -webkit-text-fill-color: green">', '{/g}', '</span>'],
  ['{pk}', '<span style="color: #FFC0CB; -webkit-text-fill-color: #FFC0CB">', '{/pk}', '</span>'],
  ['{o}', '<span style="color: #FFA500; -webkit-text-fill-color: #FFA500">', '{/o}', '</span>'],
  ['{pp}', '<span style="color: #800080; -webkit-text-fill-color: #800080">', '{/pp}', '</span>'],
  ['{w}', '<span style="color: white; -webkit-text-fill-color: white">', '{/w}', '</span>'],
  ['{su}', '<sup>', '{/su}', '</sup>'],
  ['{sb}', '<sub>', '{/sb}', '</sub>'],
  ['{p}', '<p style="margin:0">', '{/p}', '</p>'],
  ['{st}', '<strong>', '{/st}', '</strong>'],
  ['{it}', '<em>', '{/it}', '</em>'],
  ['{u}', '<span style="text-decoration: underline;">', '{/u}', '</span>'],
  ['{uc}', '<span style="text-transform: uppercase;">', '{/uc}', '</span>']
];

function escapeHtml(s) {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function renderOpenLpTags(text) {
  if (!text) return '';
  let html = escapeHtml(text);
  for (const [startTag, startHtml, endTag, endHtml] of OPENLP_TAGS) {
    if (html.includes(startTag)) {
      html = html.split(startTag).join(startHtml);
    }
    if (endTag && html.includes(endTag)) {
      html = html.split(endTag).join(endHtml);
    }
  }
  html = html.split('{br}').join('<br>');
  html = html.replace(/\n/g, '<br>');
  return html;
}

export function stripOpenLpTags(text) {
  if (!text) return '';
  return text.replace(/\{\/?(r|b|bl|y|g|pk|o|pp|w|su|sb|p|st|it|u|uc|br|preview)\}/gi, '');
}
