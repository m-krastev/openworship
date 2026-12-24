/**
 * Printable A4 Chord Sheet builder for a single song, with key transposition and notation
 * switching powered by `web/src/lib/chords.js`.
 */
import { isChord, keyName, parseChordLine, songKey, transposeText, usesGermanNotation } from './chords.js';
import { escapeHtml, htmlWords, plainWords } from './printService.js';

function sectionHeading(verseType, label, t) {
  const vt = (verseType || 'v').toLowerCase();
  const key = `verse_type_${vt}`;
  const translated = t ? t(key) : '';
  const name = translated && translated !== key ? translated : vt.toUpperCase();
  return label ? `${name} ${label}` : name;
}

function stripSplits(raw) {
  return String(raw || '')
    .replace(/\r\n/g, '\n')
    .replace(/\[--\}\{--\]/g, '\n')
    .replace(/\[---\]/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function renderChordLine(line, showChords, customTags) {
  const cleaned = plainWords(line, customTags);
  const hasChords = [...line.matchAll(/\[([^\]\n]*)\]/g)].some((m) => isChord(m[1]));
  if (!showChords) {
    // Strip chord tags and render clean lyrics
    const stripped = line.replace(/\[([^\]\n]*)\]/g, (whole, tag) => (isChord(tag) ? '' : whole));
    return `<div class="cl">${htmlWords(stripped, customTags) || '&nbsp;'}</div>`;
  }
  if (!hasChords) {
    return `<div class="cl">${htmlWords(line, customTags) || '&nbsp;'}</div>`;
  }
  const segs = parseChordLine(cleaned);
  const parts = segs.map(
    (s) =>
      `<span class="seg"><span class="ch">${escapeHtml(s.chord) || '&nbsp;'}</span><span class="ly">${escapeHtml(s.text) || '&nbsp;'}</span></span>`
  );
  return `<div class="cl chords">${parts.join('')}</div>`;
}

export const CHORD_SHEET_CSS = `
@page { size: A4; margin: 14mm 15mm 16mm; }
* { box-sizing: border-box; }
html { color: #000; background: #fff; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body {
  margin: 0;
  font-family: "Segoe UI", Arial, "Helvetica Neue", "Liberation Sans", "DejaVu Sans", sans-serif;
  font-size: 11.5pt;
  line-height: 1.38;
}
body.large { font-size: 13.5pt; line-height: 1.42; }
.sheet { margin: 0 auto; }
.cs-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 6mm;
  padding-bottom: 2.5mm;
  margin-bottom: 3.5mm;
  border-bottom: 1.5pt solid #000;
}
.cs-titles h1 { font-size: 19pt; font-weight: 700; margin: 0; line-height: 1.15; }
.cs-alt { font-size: 11pt; color: #444; margin-top: 1mm; }
.cs-key-box {
  flex-shrink: 0;
  border: 1.25pt solid #000;
  border-radius: 2mm;
  padding: 1.5mm 3.5mm;
  text-align: center;
  min-width: 24mm;
}
.cs-key-label { font-size: 7.5pt; text-transform: uppercase; letter-spacing: 0.05em; color: #333; }
.cs-key-val { font-size: 14pt; font-weight: 700; line-height: 1.2; }
.cs-key-shift { font-size: 8pt; color: #444; }
.cs-order {
  font-size: 9.5pt;
  color: #222;
  background: #f2f2f2;
  border-left: 2.5pt solid #333;
  padding: 1.5mm 3mm;
  margin: 0 0 4.5mm;
}
.cs-order strong { text-transform: uppercase; font-size: 8.5pt; letter-spacing: 0.04em; margin-right: 1.5mm; }
.cs-sec {
  margin: 0 0 4.5mm;
  break-inside: avoid;
  page-break-inside: avoid;
}
.cs-sec-head {
  font-size: 9.5pt;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: #222;
  margin-bottom: 1mm;
}
.cs-sec-body { margin-left: 3mm; }
.cl { min-height: 1.25em; }
.cl.chords { display: flex; flex-wrap: wrap; align-items: flex-end; margin-bottom: 0.6mm; }
.seg { display: inline-flex; flex-direction: column; }
.seg .ch {
  font-weight: 700;
  font-size: 0.9em;
  line-height: 1.15;
  padding-right: 2mm;
  color: #111;
}
.seg .ly { white-space: pre; }
.cs-footer {
  margin-top: 7mm;
  padding-top: 2.5mm;
  border-top: 0.75pt solid #888;
  font-size: 8.5pt;
  color: #333;
}
.cs-comments { margin-top: 1.5mm; font-style: italic; white-space: pre-wrap; }
@media screen {
  html { background: #5d6068; }
  body { padding: 14px 0; }
  .sheet {
    background: #fff;
    width: 210mm;
    min-height: 297mm;
    padding: 14mm 15mm 16mm;
    box-shadow: 0 2px 10px rgba(0, 0, 0, .45);
  }
}
@media print {
  .sheet { width: auto; padding: 0; zoom: 1 !important; }
}
`;

/**
 * Build a printable A4 chord sheet for an `EditableSong`.
 * @param {object} song EditableSong ({ title, alternate_title, authors, verse_order, copyright, ccli_number, comments, verses })
 * @param {object} opts { steps, notation, showChords, showOrder, showMeta, largeText }
 * @param {object} ctx { t, lang, customTags }
 */
export function buildChordSheet(song, opts = {}, ctx = {}) {
  const t = ctx.t || ((k) => k);
  const lang = ctx.lang || 'en';
  const customTags = ctx.customTags || [];
  const steps = Number(opts.steps) || 0;
  const showChords = opts.showChords !== false;
  const showOrder = opts.showOrder !== false;
  const showMeta = opts.showMeta !== false;
  const largeText = !!opts.largeText;

  const verses = song?.verses || [];
  const rawTexts = verses.map((v) => v.raw_text || '');
  const detectedGerman = usesGermanNotation(rawTexts);
  const notation = opts.notation || (detectedGerman ? 'german' : 'english');
  const origKey = songKey(rawTexts, detectedGerman ? 'german' : notation);
  const origKeyName = origKey ? keyName(origKey, 0, notation) : '';
  const currKeyName = origKey ? keyName(origKey, steps, notation) : '';

  const h = [];
  h.push('<header class="cs-head">');
  h.push('<div class="cs-titles">');
  h.push(`<h1>${escapeHtml(song?.title || '')}</h1>`);
  if (song?.alternate_title?.trim()) {
    h.push(`<div class="cs-alt">${escapeHtml(song.alternate_title.trim())}</div>`);
  }
  h.push('</div>');

  if (showChords && origKey) {
    const shift = steps === 0 ? '' : steps > 0 ? `+${steps}` : String(steps);
    h.push('<div class="cs-key-box">');
    h.push(`<div class="cs-key-label">${escapeHtml(t('cs_key'))}</div>`);
    h.push(`<div class="cs-key-val">${escapeHtml(currKeyName)}</div>`);
    if (shift) {
      h.push(`<div class="cs-key-shift">${escapeHtml(origKeyName)} (${escapeHtml(shift)})</div>`);
    }
    h.push('</div>');
  }
  h.push('</header>');

  if (showOrder && song?.verse_order?.trim()) {
    const order = song.verse_order.trim().toUpperCase().split(/\s+/).join(' · ');
    h.push(`<div class="cs-order"><strong>${escapeHtml(t('cs_verse_order'))}:</strong> ${escapeHtml(order)}</div>`);
  }

  for (const v of verses) {
    const heading = sectionHeading(v.verse_type, v.label, t);
    const transposed = transposeText(stripSplits(v.raw_text), steps, origKey, notation);
    const linesHtml = transposed
      .split('\n')
      .map((line) => renderChordLine(line, showChords, customTags))
      .join('');
    h.push(`<section class="cs-sec"><div class="cs-sec-head">${escapeHtml(heading)}</div><div class="cs-sec-body">${linesHtml}</div></section>`);
  }

  if (showMeta) {
    const meta = [];
    const authors = (song?.authors || []).filter((a) => a && a.trim()).join(', ');
    if (authors) meta.push(authors);
    if (song?.copyright?.trim()) {
      const c = song.copyright.trim();
      meta.push(/^(©|\(c\))/i.test(c) ? c : `© ${c}`);
    }
    if (song?.ccli_number?.trim()) meta.push(`CCLI ${song.ccli_number.trim()}`);
    if (meta.length || song?.comments?.trim()) {
      h.push('<footer class="cs-footer">');
      if (meta.length) h.push(`<div>${meta.map(escapeHtml).join(' · ')}</div>`);
      if (song?.comments?.trim()) h.push(`<div class="cs-comments">${escapeHtml(song.comments.trim())}</div>`);
      h.push('</footer>');
    }
  }

  const body = h.join('\n');
  const title = song?.title || t('cs_title');
  const html =
    `<!DOCTYPE html><html lang="${escapeHtml(lang)}"><head><meta charset="utf-8">` +
    `<title>${escapeHtml(title)}</title><style>${CHORD_SHEET_CSS}</style></head>` +
    `<body class="${largeText ? 'large' : ''}"><main class="sheet">${body}</main></body></html>`;

  return {
    html,
    body,
    title,
    hasChords: origKey != null,
    originalKey: origKeyName,
    currentKey: currKeyName,
    largeText
  };
}
