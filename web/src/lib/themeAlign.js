// OpenLP's theme alignment codes, turned into CSS the way OpenLP's display.js does it
// (openlp/core/display/html/display.js: HorizontalAlign, VerticalAlign, HorizontalAlignCSS,
// VerticalAlignCSS). Horizontal: 0 left, 1 right, 2 centre, 3 justify. Vertical: 0 top,
// 1 middle, 2 bottom. The main text box and the footer box use the same codes; only their
// fallbacks differ (main: centre / middle, footer: left / top).

const H_CSS = { 0: 'left', 1: 'right', 2: 'center', 3: 'justify' };
const V_CSS = { 0: 'flex-start', 1: 'center', 2: 'flex-end' };

/** CSS text-align for an OpenLP horizontal alignment code. */
export function hAlignCss(code, fallback = 'center') {
  return H_CSS[Number(code)] ?? fallback;
}

/** CSS justify-content (the box is a flex column) for an OpenLP vertical alignment code. */
export function vAlignCss(code, fallback = 'center') {
  return V_CSS[Number(code)] ?? fallback;
}

/**
 * The footer box's alignment declarations, as OpenLP 3.1 sets them. A theme made before
 * OpenLP 3.1 has neither field, and OpenLP then uses its defaults (0, 0): left and top.
 * Like OpenLP, a bottom-aligned footer gets a small padding below it (font_main_size / 8,
 * OpenLP uses the main font size here too).
 * @returns {string[]} CSS declarations, without trailing semicolons
 */
export function footerAlignCss(theme) {
  const h = theme?.horizontal_align_footer ?? 0;
  const v = theme?.vertical_align_footer ?? 0;
  const out = [`text-align: ${hAlignCss(h, 'left')}`, `justify-content: ${vAlignCss(v, 'flex-start')}`];
  if (Number(v) === 2) out.push(`padding-bottom: ${(theme?.font_main_size || 0) / 8}px`);
  return out;
}
