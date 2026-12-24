import { escapeHtml } from './printService.js';

function pad2(n) {
  return String(n).padStart(2, '0');
}

/** Format a local Date as YYYY-MM-DD. */
export function toIsoDate(d) {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

/**
 * Compute { from, to } ISO date strings for a quick preset:
 * '30d' | 'quarter' | 'year' | 'all'.
 */
export function datePresetRange(preset, now = new Date()) {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const to = toIsoDate(today);
  if (preset === '30d') {
    const start = new Date(today);
    start.setDate(start.getDate() - 29);
    return { from: toIsoDate(start), to };
  }
  if (preset === 'quarter') {
    const qMonth = Math.floor(today.getMonth() / 3) * 3;
    return { from: toIsoDate(new Date(today.getFullYear(), qMonth, 1)), to };
  }
  if (preset === 'year') {
    return { from: `${today.getFullYear()}-01-01`, to };
  }
  return { from: '', to: '' };
}

/**
 * Group detailed usage records by song (normalized title + CCLI #) for CCLI reporting.
 * Sorted by play count descending, then most recently used, then title.
 */
export function aggregateUsage(records) {
  const map = new Map();
  for (const r of records || []) {
    const title = (r.title || '').trim();
    const ccli = (r.ccl_number || '').trim();
    const key = `${title.toLowerCase()}\u0000${ccli}`;
    let entry = map.get(key);
    if (!entry) {
      entry = {
        title,
        authors: (r.authors || '').trim(),
        copyright: (r.copyright || '').trim(),
        ccl_number: ccli,
        count: 0,
        display_count: 0,
        printed_count: 0,
        first_date: r.usage_date || '',
        last_date: r.usage_date || ''
      };
      map.set(key, entry);
    }
    entry.count += 1;
    if ((r.source || '').toLowerCase() === 'printed') entry.printed_count += 1;
    else entry.display_count += 1;

    if (!entry.authors && r.authors) entry.authors = r.authors.trim();
    if (!entry.copyright && r.copyright) entry.copyright = r.copyright.trim();
    if (r.usage_date) {
      if (!entry.first_date || r.usage_date < entry.first_date) entry.first_date = r.usage_date;
      if (!entry.last_date || r.usage_date > entry.last_date) entry.last_date = r.usage_date;
    }
  }
  return [...map.values()].sort((a, b) => {
    if (b.count !== a.count) return b.count - a.count;
    if (b.last_date !== a.last_date) return b.last_date.localeCompare(a.last_date);
    return a.title.localeCompare(b.title);
  });
}

/** Shorten "10:15:32.123456" -> "10:15" for display. */
export function formatUsageTime(raw) {
  const s = String(raw || '').trim();
  const m = /^(\d{2}:\d{2})/.exec(s);
  return m ? m[1] : s;
}

const REPORT_CSS = `
@page { size: A4; margin: 14mm 15mm 16mm; }
* { box-sizing: border-box; }
html { color: #000; background: #fff; }
body {
  margin: 0;
  font-family: "Segoe UI", Arial, "Helvetica Neue", "Liberation Sans", "DejaVu Sans", sans-serif;
  font-size: 10pt;
  line-height: 1.35;
}
h1 { font-size: 16pt; margin: 0 0 2mm; padding-bottom: 2mm; border-bottom: 1.5pt solid #000; }
.meta { display: flex; flex-wrap: wrap; gap: 4mm 10mm; font-size: 9.5pt; color: #333; margin: 2mm 0 5mm; }
.meta strong { color: #000; }
table { width: 100%; border-collapse: collapse; margin-top: 2mm; }
th, td { border-bottom: 0.5pt solid #ccc; padding: 1.6mm 2mm; text-align: left; vertical-align: top; }
th { font-size: 8.5pt; text-transform: uppercase; letter-spacing: 0.03em; border-bottom: 1pt solid #000; color: #222; }
td.num, th.num { text-align: right; white-space: nowrap; }
td.nowrap { white-space: nowrap; }
.empty { color: #555; font-style: italic; margin-top: 6mm; }
`;

/**
 * Build a standalone A4-ready HTML document for printing the Song Usage / CCLI Report.
 */
export function buildUsageReportHtml(records, summary, opts) {
  const { from = '', to = '', mode = 'summary', churchCcli = '', lang = 'en', t } = opts;
  const title = t('usage_report_title');
  const period =
    from && to
      ? `${from} – ${to}`
      : from
        ? `${from} – …`
        : to
          ? `… – ${to}`
          : t('usage_preset_all');
  const today = toIsoDate(new Date());

  const metaParts = [
    `<span><strong>${escapeHtml(t('usage_report_period'))}:</strong> ${escapeHtml(period)}</span>`,
    `<span><strong>${escapeHtml(t('usage_total_plays').replace('{n}', String(records.length)))}</strong> · ${escapeHtml(t('usage_unique_songs').replace('{n}', String(summary.length)))}</span>`
  ];
  if (churchCcli && churchCcli.trim()) {
    metaParts.push(
      `<span><strong>${escapeHtml(t('usage_ccli_licence'))}:</strong> ${escapeHtml(churchCcli.trim())}</span>`
    );
  }
  metaParts.push(`<span><strong>${escapeHtml(t('usage_report_generated'))}:</strong> ${escapeHtml(today)}</span>`);

  let tableHtml = '';
  if (records.length === 0) {
    tableHtml = `<p class="empty">${escapeHtml(t('usage_empty'))}</p>`;
  } else if (mode === 'summary') {
    const rows = summary
      .map(
        (s) =>
          `<tr><td>${escapeHtml(s.title)}</td><td>${escapeHtml(s.authors)}</td>` +
          `<td class="nowrap">${escapeHtml(s.ccl_number || '—')}</td>` +
          `<td class="num"><strong>${s.count}</strong></td>` +
          `<td class="nowrap">${escapeHtml(s.last_date)}</td></tr>`
      )
      .join('\n');
    tableHtml = `<table>
      <thead><tr>
        <th>${escapeHtml(t('usage_col_title'))}</th>
        <th>${escapeHtml(t('usage_col_authors'))}</th>
        <th>${escapeHtml(t('usage_col_ccli'))}</th>
        <th class="num">${escapeHtml(t('usage_col_plays'))}</th>
        <th>${escapeHtml(t('usage_col_last_used'))}</th>
      </tr></thead>
      <tbody>${rows}</tbody>
    </table>`;
  } else {
    const rows = records
      .map((r) => {
        const src = (r.source || '').toLowerCase() === 'printed' ? t('usage_source_printed') : t('usage_source_display');
        return (
          `<tr><td class="nowrap">${escapeHtml(r.usage_date)}</td>` +
          `<td class="nowrap">${escapeHtml(formatUsageTime(r.usage_time))}</td>` +
          `<td>${escapeHtml(r.title)}</td><td>${escapeHtml(r.authors)}</td>` +
          `<td class="nowrap">${escapeHtml(r.ccl_number || '—')}</td>` +
          `<td class="nowrap">${escapeHtml(src)}</td></tr>`
        );
      })
      .join('\n');
    tableHtml = `<table>
      <thead><tr>
        <th>${escapeHtml(t('usage_col_date'))}</th>
        <th>${escapeHtml(t('usage_col_time'))}</th>
        <th>${escapeHtml(t('usage_col_title'))}</th>
        <th>${escapeHtml(t('usage_col_authors'))}</th>
        <th>${escapeHtml(t('usage_col_ccli'))}</th>
        <th>${escapeHtml(t('usage_col_source'))}</th>
      </tr></thead>
      <tbody>${rows}</tbody>
    </table>`;
  }

  return (
    `<!DOCTYPE html><html lang="${escapeHtml(lang)}"><head><meta charset="utf-8">` +
    `<title>${escapeHtml(title)}</title><style>${REPORT_CSS}</style></head>` +
    `<body><h1>${escapeHtml(title)}</h1><div class="meta">${metaParts.join('')}</div>${tableHtml}</body></html>`
  );
}
