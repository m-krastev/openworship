/**
 * Print Service Order (OpenLP's File → Print Service): turns the service into an A4 sheet for
 * the band and the plain text for "Copy as Text". Built only while the print dialog is open.
 *
 * Classes follow OpenLP's printserviceform.py (serviceTitle, item, itemTitle, itemText,
 * itemFooter, itemNotes, media, customNotes, newPage) so the sheet reads the same way.
 */
import { mediaLabel } from './items.js';
import { trCount } from './i18n.js';
import { isChord, parseChordLine } from './chords.js';

const MEDIA_AUDIO = /\.(mp3|wav|ogg|oga|flac|m4a|aac|wma|opus)$/i;

export function escapeHtml(s) {
  return String(s ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/** OpenLP's optional / forced slide split markers; not part of the words. */
function stripSplitMarkers(text) {
  return String(text ?? '')
    .replace(/\[--\}\{--\]/g, '')
    .replace(/\[---\]/g, '')
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

// Formatting tags that make sense on paper; colours (and custom tags) are dropped, because the
// sheet is black on white.
const PAPER_TAGS = {
  su: ['<sup>', '</sup>'],
  sb: ['<sub>', '</sub>'],
  st: ['<strong>', '</strong>'],
  it: ['<em>', '</em>'],
  u: ['<u>', '</u>'],
  uc: ['<span class="uc">', '</span>']
};

function customTagStrings(customTags) {
  const out = [];
  for (const t of customTags || []) {
    if (t.start_tag) out.push(t.start_tag);
    if (t.end_tag) out.push(t.end_tag);
  }
  return out;
}

/** Words without any OpenLP tags, for plain text. */
export function plainWords(text, customTags = []) {
  let out = stripSplitMarkers(text);
  for (const s of customTagStrings(customTags)) out = out.split(s).join('');
  out = out.replace(/\{br\}/gi, '\n');
  return out.replace(/\{\/?(r|b|bl|y|g|pk|o|pp|w|su|sb|p|st|it|u|uc|preview)\}/gi, '');
}

/** Words as HTML: escaped, paper-friendly tags kept, line breaks as <br>. */
export function htmlWords(text, customTags = []) {
  let out = stripSplitMarkers(text);
  for (const s of customTagStrings(customTags)) out = out.split(s).join('');
  out = escapeHtml(out).replace(/\{br\}/gi, '\n');
  out = out.replace(/\{(\/?)(su|sb|st|it|u|uc)\}/gi, (_, close, tag) => PAPER_TAGS[tag.toLowerCase()][close ? 1 : 0]);
  out = out.replace(/\{\/?(r|b|bl|y|g|pk|o|pp|w|p|preview)\}/gi, '');
  return out.replace(/\n/g, '<br>');
}

/** One lyric line with its [chords] set above the syllables. */
function chordLineHtml(line, customTags) {
  if (![...line.matchAll(/\[([^\]]*)\]/g)].some((m) => isChord(m[1]))) return `<div class="cl">${htmlWords(line, customTags) || '&nbsp;'}</div>`;
  const segs = parseChordLine(plainWords(line, customTags));
  const parts = segs.map(
    (s) =>
      `<span class="seg"><span class="ch">${escapeHtml(s.chord) || '&nbsp;'}</span><span class="ly">${escapeHtml(s.text) || '&nbsp;'}</span></span>`
  );
  return `<div class="cl chords">${parts.join('')}</div>`;
}

function chordsHtml(raw, customTags) {
  return stripSplitMarkers(raw)
    .split('\n')
    .map((l) => chordLineHtml(l, customTags))
    .join('');
}

/** Plain-text line with chords: "[E]ДОЙДЕ" stays as ChordPro, which every band app reads. */
function chordsText(raw, customTags) {
  return plainWords(raw, customTags);
}

/** "1:35", "1:02:03" (OpenLP prints a timedelta, e.g. 0:01:35). */
export function formatLength(seconds) {
  if (seconds == null || !Number.isFinite(seconds)) return null;
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/**
 * Song sections in service order. Pages of one section that follow each other are joined; a
 * section that was already printed in full appears again only as its tag ("C1 — repeat"), so
 * the band sees the order without the words twice.
 */
export function songSections(item) {
  const out = [];
  const seen = new Set();
  let prevKey = null;
  for (const sl of item.slides || []) {
    const key = (sl.openlp_key || sl.tag || '').toLowerCase();
    const last = out[out.length - 1];
    if (last && !last.repeat && key && key === prevKey && !last.texts.includes(sl.text)) {
      last.texts.push(sl.text);
      last.raws.push(sl.raw_text || sl.text);
      continue;
    }
    const sig = `${key}\u0000${sl.text}`;
    const repeat = seen.has(sig);
    seen.add(sig);
    out.push({ tag: sl.tag || '', repeat, texts: [sl.text], raws: [sl.raw_text || sl.text] });
    prevKey = key;
  }
  return out;
}

/** Verse number for a slide whose text has none (one verse per slide is shown without it). */
function numbered(text, m, firstChapter) {
  if (!text || !m || /\{su\}/i.test(text)) return text || '';
  const v = m.start_verse ?? m.verse;
  const label = m.chapter !== firstChapter ? `${m.chapter}:${v}` : `${v}`;
  return `{su}${label}{/su}\u00a0${text}`;
}

/** Bible slides as passages: a verse that runs on over two slides is joined back together. */
function bibleRows(item) {
  const rows = [];
  let prev = null;
  const firstChapter = item.slides?.[0]?.bible_meta?.chapter;
  for (const sl of item.slides || []) {
    const m = sl.bible_meta;
    const pm = prev?.bible_meta;
    const continues =
      m && pm && m.chapter === pm.chapter && m.book_id === pm.book_id && (m.start_verse ?? m.verse) === pm.verse;
    if (continues && rows.length) {
      const r = rows[rows.length - 1];
      r.text += ' ' + (sl.text || '');
      if (sl.second_text) r.second = (r.second ? r.second + ' ' : '') + sl.second_text;
    } else {
      rows.push({ text: numbered(sl.text, m, firstChapter), second: numbered(sl.second_text, m, firstChapter) });
    }
    prev = sl;
  }
  return rows;
}

function songFooterParts(item) {
  const parts = [];
  const authors = (item.authors || '').trim();
  if (authors && authors !== 'Author Unknown') parts.push(authors);
  const copyright = (item.copyright || '').trim();
  if (copyright) parts.push(/^(©|\(c\))/i.test(copyright) ? copyright : `© ${copyright}`);
  const ccli = (item.ccli_number || '').trim();
  if (ccli) parts.push(`CCLI ${ccli}`);
  return parts;
}

function customFooterParts(item) {
  // A custom slide's credits travel as its slides' footer.
  const credits = (item.authors || item.slides?.[0]?.footer || '').trim();
  return credits ? [credits] : [];
}

export const PRINT_CSS = `
@page { size: A4; margin: 14mm 15mm 16mm; }
* { box-sizing: border-box; }
html { color: #000; background: #fff; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body {
  margin: 0;
  font-family: "Segoe UI", Arial, "Helvetica Neue", "Liberation Sans", "DejaVu Sans", sans-serif;
  font-size: 11.5pt;
  line-height: 1.35;
}
.sheet { margin: 0 auto; }
.serviceTitle { font-size: 19pt; font-weight: 700; margin: 0 0 2mm; padding-bottom: 2mm; border-bottom: 1.5pt solid #000; }
.item { margin: 0 0 6mm; }
.itemTitle {
  font-size: 13.5pt; font-weight: 700; margin: 5mm 0 1.5mm;
  display: flex; align-items: baseline; gap: 2.5mm;
  break-after: avoid; page-break-after: avoid;
}
.itemTitle .num { min-width: 7mm; }
.itemTitle .kind { margin-left: auto; font-size: 8.5pt; font-weight: 400; color: #444; text-transform: uppercase; letter-spacing: 0.04em; }
.itemMeta { color: #333; font-size: 10pt; margin: -0.5mm 0 1.5mm 9.5mm; }
.itemText { margin-left: 9.5mm; }
.sec { display: grid; grid-template-columns: 10mm 1fr; column-gap: 2mm; margin: 0 0 2.6mm; break-inside: avoid; page-break-inside: avoid; }
.sec .tag { font-weight: 700; font-size: 9.5pt; padding-top: 0.6mm; }
.sec.repeat { margin-bottom: 1.6mm; }
.sec.repeat .words { font-style: italic; color: #333; }
.block { margin: 0 0 2.6mm; break-inside: avoid; page-break-inside: avoid; }
.bible .verse { margin: 0 0 1.4mm; }
.bible sup { font-size: 7pt; font-weight: 700; }
.bible.two { display: grid; grid-template-columns: 1fr 1fr; column-gap: 6mm; }
.uc { text-transform: uppercase; }
.cl { min-height: 1.2em; }
.cl.chords { display: flex; flex-wrap: wrap; align-items: flex-end; }
.seg { display: inline-flex; flex-direction: column; }
.seg .ch { font-weight: 700; font-size: 9.5pt; line-height: 1.15; padding-right: 1.5mm; }
.seg .ly { white-space: pre; }
.itemFooter { font-size: 8.5pt; color: #333; margin: 1mm 0 0 9.5mm; }
.itemNotes, .media { font-size: 10pt; margin: 1.2mm 0 0 9.5mm; }
.itemNotesTitle, .mediaTitle, .customNotesTitle { font-weight: 700; }
.itemNotesText, .customNotesText { white-space: pre-wrap; }
.imageList { margin: 0 0 0 9.5mm; padding-left: 5mm; }
.customNotes { margin-top: 6mm; padding-top: 2mm; border-top: 0.75pt solid #000; font-size: 10.5pt; }
.newPage { break-before: page; page-break-before: always; }
.empty { color: #444; font-style: italic; }
@media screen {
  html { background: #5d6068; }
  body { padding: 14px 0; }
  .sheet {
    background: #fff; width: 210mm; min-height: 297mm; padding: 14mm 15mm 16mm;
    box-shadow: 0 2px 10px rgba(0,0,0,.45);
  }
  .newPage { margin-top: 10mm; padding-top: 6mm; border-top: 1px dashed #888; }
}
@media print {
  .sheet { width: auto; padding: 0; zoom: 1 !important; }
}
`;

/**
 * Build the sheet.
 * @param {object[]} service service items
 * @param {object} o options: title, footer (service note), slide_text, page_break, notes,
 *   media_length, copyright, chords
 * @param {object} ctx { t: (key) => string, lang, lengths: {path: seconds|null|undefined}, customTags }
 * @returns {{ html: string, text: string, body: string, title: string }} the whole document, its
 *   plain text, and the inside of `<main class="sheet">` plus the title for updating a preview in place
 */
export function buildServiceSheet(service, o, ctx) {
  const t = ctx.t;
  const customTags = ctx.customTags || [];
  const lengths = ctx.lengths || {};
  const title = (o.title || '').trim() || t('print_default_title');
  const kindLabel = { song: t('print_kind_song'), bible: t('print_kind_bible'), custom: t('print_kind_custom'), media: t('print_kind_media'), image: t('print_kind_image'), presentation: t('print_kind_presentation'), web: t('print_kind_web') };

  const h = [];
  const x = [];
  h.push(`<h1 class="serviceTitle">${escapeHtml(title)}</h1>`);
  x.push(title, '');

  if (!service.length) {
    h.push(`<p class="empty">${escapeHtml(t('print_empty'))}</p>`);
    x.push(t('print_empty'), '');
  }

  let textItems = 0;
  service.forEach((item, idx) => {
    const num = `${idx + 1}.`;
    const isText = item.kind === 'song' || item.kind === 'bible' || item.kind === 'custom';
    const withText = o.slide_text && isText && (item.slides || []).some((s) => (s.text || '').trim());
    const newPage = o.slide_text && o.page_break && withText && textItems > 0;
    if (withText) textItems++;

    h.push(`<section class="item item-${escapeHtml(item.kind)}${newPage ? ' newPage' : ''}">`);
    h.push(
      `<h2 class="itemTitle"><span class="num">${num}</span><span class="title">${escapeHtml(item.title)}</span>` +
        `<span class="kind">${escapeHtml(kindLabel[item.kind] || item.kind)}</span></h2>`
    );
    x.push(`${num} ${item.title}`);

    if ((item.kind === 'bible' || item.kind === 'web') && item.subtitle) {
      h.push(`<div class="itemMeta">${escapeHtml(item.subtitle)}</div>`);
      x.push(`   ${item.subtitle}`);
    }

    if (withText) {
      x.push('');
      if (item.kind === 'song') {
        h.push('<div class="itemText song">');
        for (const sec of songSections(item)) {
          if (sec.repeat) {
            h.push(`<div class="sec repeat"><div class="tag">${escapeHtml(sec.tag)}</div><div class="words">(${escapeHtml(t('print_repeat'))})</div></div>`);
            x.push(`${sec.tag} (${t('print_repeat')})`, '');
            continue;
          }
          const words = o.chords
            ? sec.raws.map((r) => chordsHtml(r, customTags)).join('<div class="cl"></div>')
            : sec.texts.map((tx) => htmlWords(tx, customTags)).join('<br>');
          h.push(`<div class="sec"><div class="tag">${escapeHtml(sec.tag)}</div><div class="words">${words}</div></div>`);
          x.push(sec.tag);
          x.push((o.chords ? sec.raws.map((r) => chordsText(r, customTags)) : sec.texts.map((tx) => plainWords(tx, customTags))).join('\n'));
          x.push('');
        }
        h.push('</div>');
      } else if (item.kind === 'bible') {
        const rows = bibleRows(item);
        const two = rows.some((r) => r.second);
        h.push(`<div class="itemText bible${two ? ' two' : ''}">`);
        for (const r of rows) {
          h.push(`<div class="verse">${htmlWords(r.text, customTags)}</div>`);
          if (two) h.push(`<div class="verse">${htmlWords(r.second, customTags)}</div>`);
          x.push(plainWords(r.text, customTags).replace(/ /g, ' '));
          if (two && r.second) x.push(plainWords(r.second, customTags).replace(/ /g, ' '));
        }
        h.push('</div>');
        x.push('');
      } else {
        h.push('<div class="itemText custom">');
        for (const sl of item.slides || []) {
          if (!(sl.text || '').trim()) continue;
          h.push(`<div class="block">${htmlWords(sl.text, customTags)}</div>`);
          x.push(plainWords(sl.text, customTags), '');
        }
        h.push('</div>');
      }
    } else if (o.slide_text && item.kind === 'image') {
      // OpenLP lists the image names of an image item.
      h.push('<ol class="imageList">');
      for (const sl of item.slides || []) {
        const name = sl.text || sl.tag || '';
        h.push(`<li>${escapeHtml(name)}</li>`);
        x.push(`   - ${name}`);
      }
      h.push('</ol>');
    } else if (o.slide_text && item.kind === 'presentation') {
      // OpenLP prints only a presentation's title (its file name); the page count tells the band
      // how long it is. The file is named too when the title differs from it.
      const pages = (item.slides || []).length;
      const file = (item.media_path || '').split(/[\\/]/).pop() || '';
      const parts = [trCount(ctx.lang || 'en', pages, 'print_page_one', 'print_pages')];
      if (file && file !== item.title) parts.push(file);
      h.push(`<div class="itemMeta">${escapeHtml(parts.join(' · '))}</div>`);
      x.push(`   ${parts.join(' · ')}`);
    }

    if (o.copyright) {
      const parts = item.kind === 'song' ? songFooterParts(item) : item.kind === 'custom' ? customFooterParts(item) : [];
      if (parts.length) {
        h.push(`<div class="itemFooter">${parts.map(escapeHtml).join(' · ')}</div>`);
        x.push(parts.join(' · '));
      }
    }

    if (o.notes && (item.notes || '').trim()) {
      h.push(
        `<div class="itemNotes"><span class="itemNotesTitle">${escapeHtml(t('print_notes_label'))}</span> ` +
          `<span class="itemNotesText">${escapeHtml(item.notes.trim())}</span></div>`
      );
      x.push(`${t('print_notes_label')} ${item.notes.trim()}`);
    }

    if (item.kind === 'media' && o.media_length) {
      const path = item.media_path || '';
      const known = Object.prototype.hasOwnProperty.call(lengths, path);
      const len = known ? formatLength(lengths[path]) : null;
      const value = len ?? (known ? t('print_length_unknown') : '…');
      const file = mediaLabel(path, item.title);
      const kind = MEDIA_AUDIO.test(path) ? t('print_audio') : t('print_video');
      const fileNote = file && file !== item.title ? ` · ${file}` : '';
      h.push(
        `<div class="media"><span class="mediaTitle">${escapeHtml(t('print_playing_time'))}</span> ` +
          `<span class="mediaText">${escapeHtml(value)}</span> <span class="mediaKind">· ${escapeHtml(kind)}${escapeHtml(fileNote)}</span></div>`
      );
      x.push(`${t('print_playing_time')} ${value}${fileNote}`);
    }

    h.push('</section>');
    if (x[x.length - 1] !== '') x.push('');
  });

  const footer = (o.footer || '').trim();
  if (footer) {
    h.push(
      `<div class="customNotes"><span class="customNotesTitle">${escapeHtml(t('print_service_notes_label'))}</span> ` +
        `<span class="customNotesText">${escapeHtml(footer)}</span></div>`
    );
    x.push(`${t('print_service_notes_label')} ${footer}`, '');
  }

  const body = h.join('\n');
  const html =
    `<!DOCTYPE html><html lang="${escapeHtml(ctx.lang || 'en')}"><head><meta charset="utf-8">` +
    `<title>${escapeHtml(title)}</title><style>${PRINT_CSS}</style></head>` +
    `<body><main class="sheet">${body}</main></body></html>`;
  const text = x.join('\n').replace(/\n{3,}/g, '\n\n').trim() + '\n';
  return { html, text, body, title };
}
