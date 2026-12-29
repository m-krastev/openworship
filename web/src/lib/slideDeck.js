/**
 * Print Service, "Slides": the slides as the projector shows them, 1, 2 or 4 on a page, with the
 * notes beside them. Each is a 1920x1080 slide made small, with the same text box as everywhere
 * (lib/slideText.js): the lines break at the same words, and the words stay words in a PDF. The
 * browser prints it, or saves it as a PDF, like the text sheet (lib/printService.js).
 */
import { pictureUrl } from './api.js';
import { renderBalancedLines } from './balancedLines.js';
import { capsForItem } from './caps.js';
import { renderOpenLpTags } from './formatTags.js';
import { mediaLabel } from './items.js';
import { clockText, countdownText, itemBoxStyle } from './layoutItems.js';
import { escapeHtml } from './printService.js';
import { cardBackground, cssColor } from './slideGrid.js';
import { footerBoxStyle, footerShown, mainBoxStyle } from './slideText.js';

export const PER_PAGE = [1, 2, 4];

/** Millimetres. The paper (A4), how wide a slide is on it, and the columns of slides. */
const PAGES = {
  1: { w: 297, h: 210, slide: 277, cols: 1 },
  2: { w: 210, h: 297, slide: 190, cols: 1 },
  4: { w: 297, h: 210, slide: 135, cols: 2 }
};
const WITH_NOTES = {
  1: { w: 297, h: 210, slide: 190, cols: 1 },
  2: { w: 210, h: 297, slide: 120, cols: 1 },
  4: { w: 210, h: 297, slide: 100, cols: 1 }
};
const MARGIN = 10;
const PX_PER_MM = 96 / 25.4;

/* With notes a slide's row grows with them, and what doesn't fit goes on to the next page: nothing of
   them is ever cut. The rows are plain blocks then: a browser divides those between pages. */
const notesCss = (p, rows) => `
.page { display: block; height: auto; min-height: ${p.h}mm; overflow: visible; -webkit-box-decoration-break: clone; box-decoration-break: clone; }
.cell { min-height: ${((p.h - 2 * MARGIN) / rows - 0.2).toFixed(2)}mm; }
.notes { flex: 1; min-width: 0; align-self: flex-start; min-height: ${(p.slide * 9) / 16}mm; margin-bottom: 4mm; padding-left: 4mm; border-left: 0.75pt solid #999; font-size: 11pt; line-height: 1.35; white-space: pre-wrap; overflow-wrap: anywhere; }
.notes p { margin: 0 0 2mm; }`;

const deckCss = (p, rows, notes) => `
@page { size: ${p.w}mm ${p.h}mm; margin: 0; }
* { box-sizing: border-box; }
html { color: #000; background: #fff; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { margin: 0; font-family: "Segoe UI", Arial, "Helvetica Neue", "Liberation Sans", "DejaVu Sans", sans-serif; }
.page {
  width: ${p.w}mm; height: ${p.h}mm; padding: ${MARGIN}mm; overflow: hidden; background: #fff;
  display: grid; grid-template-columns: repeat(${p.cols}, 1fr); grid-template-rows: repeat(${rows}, 1fr); column-gap: 7mm;
  break-after: page; break-inside: avoid;
}
.page:last-child { break-after: auto; }
.cell { min-width: 0; min-height: 0; display: flex; gap: 6mm; break-inside: avoid; }
.left { flex: none; width: ${p.slide}mm; }
/* (contain: a slide is never cut by the end of a page. Without it the browser cuts the stage by its
   size before it is made small, and the last lines are gone.) */
.slide { contain: strict; position: relative; width: ${p.slide}mm; height: ${(p.slide * 9) / 16}mm; overflow: hidden; background: #000; }
.stage { position: absolute; left: 0; top: 0; width: 1920px; height: 1080px; transform: scale(${((p.slide * PX_PER_MM) / 1920).toFixed(5)}); transform-origin: 0 0; }
.stage > img { position: absolute; inset: 0; width: 100%; height: 100%; }
.back { object-fit: cover; }
.picture { object-fit: contain; }
.box { position: absolute; display: flex; flex-direction: column; overflow: hidden; overflow-wrap: break-word; }
.dual { display: grid; grid-template-columns: 1fr 1fr; gap: 40px; }
.balanced .ow-line { text-wrap: balance; }
.box sup { position: relative; top: -0.45em; font-size: 0.75em; line-height: 0; vertical-align: baseline; }
.placed { position: absolute; display: flex; align-items: center; overflow: hidden; line-height: 1.15; font-family: Arial, sans-serif; }
.placed span { white-space: pre-wrap; overflow-wrap: anywhere; max-width: 100%; }
.placed img { width: 100%; height: 100%; }
.name { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; padding: 120px; text-align: center; color: #fff; font: 700 64px/1.3 Arial, sans-serif; overflow-wrap: anywhere; }
.caption { display: flex; gap: 2.5mm; height: 6mm; padding-top: 1mm; font-size: 9pt; line-height: 5mm; color: #333; }
.caption .title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.caption .tag { font-weight: 700; }
.caption .count { margin-left: auto; }
${notes ? notesCss(p, rows) : ''}
.empty { font-style: italic; color: #444; }
@media screen {
  html { background: #5d6068; }
  body { padding: 14px 0; }
  .sheet { width: ${p.w}mm; margin: 0 auto; }
  .page { margin-bottom: 5mm; box-shadow: 0 2px 10px rgba(0,0,0,.45); }
}
@media print { .sheet { zoom: 1 !important; } }
`;

/** An item placed on the slide (lib/layoutItems.js), as it is before any time has passed. */
function placedHtml(it, now) {
  if (it.type === 'image') {
    if (!it.image?.path) return '';
    return `<div class="placed" style="${escapeHtml(itemBoxStyle(it))}"><img src="${escapeHtml(pictureUrl(it.image.path, 960))}" alt="" style="object-fit: ${it.image.fit === 'cover' ? 'cover' : 'contain'}"></div>`;
  }
  const text = it.type === 'countdown' ? countdownText(it, now, now) : it.type === 'clock' ? clockText(it, now) : it.text;
  return text ? `<div class="placed" style="${escapeHtml(itemBoxStyle(it))}"><span>${escapeHtml(text)}</span></div>` : '';
}

/** One slide, 1920x1080. */
function slideHtml(item, sl, idx, theme, o, ctx) {
  const width = o.per_page === 4 ? 960 : 1920;
  const stage = (background, inside) => `<div class="stage" style="background: ${escapeHtml(background)}">${inside}</div>`;
  // Nothing of a video or a web page can be printed: its name.
  if (item.kind === 'media' || item.kind === 'web') {
    const name = item.kind === 'media' ? mediaLabel(item.media_path, item.title) || item.title : item.title;
    return stage('#1b1d23', `<div class="name">${escapeHtml(name)}</div>`);
  }
  const photo = theme?.background_type === 'image' && theme.bg_url ? `${theme.bg_url}${theme.bg_url.includes('?') ? '&' : '?'}w=${width}` : '';
  const back = photo ? `<img class="back" src="${escapeHtml(photo)}" alt="">` : '';
  if (sl.image) {
    const color = theme ? cardBackground(theme, false) : cssColor(ctx.imageBackground);
    return stage(color, `${back}<img class="picture" src="${escapeHtml(pictureUrl(sl.image, width))}" alt="">`);
  }
  const words = (text) => (ctx.balance ? renderBalancedLines(text, ctx.customTags) : renderOpenLpTags(text, ctx.customTags));
  // (The rim of an outline, not all of its steps: the same to the eye, and a PDF a tenth of the size.)
  const box = mainBoxStyle(theme, { caps: capsForItem(ctx.allCaps, item), light: true });
  const html =
    sl.second_text != null
      ? `<div class="dual"><div>${words(sl.text || '')}</div><div>${words(sl.second_text)}</div></div>`
      : `<div>${words(sl.text || '')}</div>`;
  const number = ctx.slideNumbers ? `${idx + 1}/${item.slides.length}` : '';
  const footer = sl.footer && number ? `${sl.footer} (${number})` : sl.footer || number;
  const foot = footerShown(theme, footer) ? `<div class="box" style="${escapeHtml(footerBoxStyle(theme, { light: true }))}">${escapeHtml(footer)}</div>` : '';
  const placed = (ctx.placedFor?.(item, idx) ?? []).map((it) => placedHtml(it, ctx.now ?? Date.now())).join('');
  return stage(cardBackground(theme, false), `${back}<div class="box${ctx.balance ? ' balanced' : ''}" style="${escapeHtml(box)}">${html}</div>${foot}${placed}`);
}

/**
 * Build the pages.
 * @param {object[]} service service items
 * @param {object} o options: title, per_page (1, 2, 4), deck_notes, deck_captions
 * @param {object} ctx { t, lang, themeFor(item), notesFor(item, slide) => [string], placedFor(item, slide) => [item],
 *   customTags, allCaps, balance, imageBackground, slideNumbers }
 * @returns {{ html, body, css, title, page: { w, h } }} like buildServiceSheet; the paper in mm
 */
export function buildSlideDeck(service, o, ctx) {
  const per = PER_PAGE.includes(o.per_page) ? o.per_page : 2;
  const page = (o.deck_notes ? WITH_NOTES : PAGES)[per];
  const css = deckCss(page, per / page.cols, !!o.deck_notes);
  const title = (o.title || '').trim() || ctx.t('print_default_title');
  const cells = service.flatMap((item, row) => {
    const theme = ctx.themeFor?.(item) ?? null;
    return (item.slides ?? []).map((sl, idx) => {
      const caption = o.deck_captions
        ? `<div class="caption"><span class="title">${service.length > 1 ? `${row + 1}. ` : ''}${escapeHtml(item.title)}</span><span class="tag">${escapeHtml(sl.tag || '')}</span>` +
          `<span class="count">${idx + 1}/${item.slides.length}</span></div>`
        : '';
      const notes = o.deck_notes ? `<div class="notes">${(ctx.notesFor?.(item, idx) ?? []).map((n) => `<p>${escapeHtml(n)}</p>`).join('')}</div>` : '';
      return `<div class="cell" data-name="${escapeHtml([item.title, sl.tag].filter(Boolean).join(' · '))}"><div class="left"><div class="slide">${slideHtml(item, sl, idx, theme, { ...o, per_page: per }, ctx)}</div>${caption}</div>${notes}</div>`;
    });
  });
  const pages = [];
  for (let i = 0; i < cells.length; i += per) pages.push(`<section class="page">${cells.slice(i, i + per).join('\n')}</section>`);
  const body = pages.join('\n') || `<section class="page"><p class="empty">${escapeHtml(ctx.t('print_empty'))}</p></section>`;
  const html =
    `<!DOCTYPE html><html lang="${escapeHtml(ctx.lang || 'en')}"><head><meta charset="utf-8">` +
    `<title>${escapeHtml(title)}</title><style>${css}</style></head><body><main class="sheet">${body}</main></body></html>`;
  return { html, body, css, title, page: { w: page.w, h: page.h } };
}
