// Browsing Planning Center plans by date (Planning Center panel). A plan here is the server's
// PcoPlan ({ id, title, series_title, dates, sort_date, items_count, past }).
//
// Planning Center's `sort_date` carries the church's local time with a "Z" on it, so the
// day of a plan is read from its first ten characters and never converted between zones.

/** "2025-12-07" for a plan (or '' when Planning Center gave no date). */
export function planDay(p) {
  const d = String(p?.sort_date || '').slice(0, 10);
  return /^\d{4}-\d{2}-\d{2}$/.test(d) ? d : '';
}

/** A YYYY-MM-DD string as a local Date at noon (no zone can move it to another day). */
export function dayDate(ymd) {
  const [y, m, d] = ymd.split('-').map(Number);
  return new Date(y, m - 1, d, 12);
}

/** Today (local) as YYYY-MM-DD. */
export function todayYmd(now = new Date()) {
  const p = (n) => String(n).padStart(2, '0');
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

/** Whether s is a real YYYY-MM-DD date (what the server accepts). */
export function isYmd(s) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(s || '')) return false;
  const d = dayDate(s);
  return todayYmd(d) === s && d.getFullYear() >= 1900;
}

/** "2025-12" -> "2025-11" / "2026-01". */
export function shiftMonth(ym, by) {
  const [y, m] = ym.split('-').map(Number);
  const i = y * 12 + (m - 1) + by;
  return `${Math.floor(i / 12)}-${String((i % 12) + 1).padStart(2, '0')}`;
}

function daysBetween(a, b) {
  return Math.round((dayDate(a) - dayDate(b)) / 86400000);
}

/**
 * The plan nearest to a day: { plan, exact, days } (days = distance, 0 when on that day), or
 * null for no plans. On a tie the earlier plan wins (the service that already happened).
 */
export function nearestPlan(plans, ymd) {
  let best = null;
  for (const p of plans) {
    const d = planDay(p);
    if (!d) continue;
    const days = Math.abs(daysBetween(d, ymd));
    if (!best || days < best.days || (days === best.days && d < planDay(best.plan))) best = { plan: p, days };
  }
  return best && { ...best, exact: best.days === 0 };
}

/** Add plans to a list, once per id, keeping the list's order. */
export function mergePlans(list, more) {
  const seen = new Set(list.map((p) => p.id));
  return [...list, ...more.filter((p) => !seen.has(p.id) && seen.add(p.id))];
}

/** The text a filter is matched against: titles, Planning Center's dates, and the day as
 *  "2025-12-24", "24.12.2025" and "24.12" (also "7.12" for the 7th). */
export function planSearchText(p, label = '') {
  const d = planDay(p);
  const parts = [p.title, p.series_title, p.dates, label];
  if (d) {
    const [y, m, dd] = d.split('-');
    const dn = String(Number(dd));
    const mn = String(Number(m));
    parts.push(d, `${dd}.${m}.${y}`, `${dn}.${mn}.${y}`, `${dd}.${m}`, `${dn}.${mn}`, `${dd}/${m}/${y}`);
  }
  return parts.filter(Boolean).join(' ').toLocaleLowerCase();
}

/** Plans whose text holds every word of the filter (case-insensitive). */
export function filterPlans(plans, query, labelOf = () => '') {
  const words = String(query || '').toLocaleLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return plans;
  return plans.filter((p) => {
    const text = planSearchText(p, labelOf(p));
    return words.every((w) => text.includes(w));
  });
}

/** "Sun, December 7, 2025" / "нд, 7 декември 2025 г." for a plan, else Planning Center's dates. */
export function planDateLabel(p, locale) {
  const d = planDay(p);
  if (!d) return p?.dates || '';
  try {
    return dayDate(d).toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric' });
  } catch {
    return p.dates || d;
  }
}

export function dayLabel(ymd, locale) {
  try {
    return dayDate(ymd).toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric' });
  } catch {
    return ymd;
  }
}

/** "December 2025" / "декември 2025 г." */
export function monthLabel(ym, locale) {
  try {
    return dayDate(`${ym}-01`).toLocaleDateString(locale, { month: 'long', year: 'numeric' });
  } catch {
    return ym;
  }
}

/** A plan's title and series ("ЦВЕТНИЦА", "ВЕЛИКДЕН"); the series only when it adds something. */
export function planNameParts(p) {
  const t = (p?.title || '').trim();
  const s = (p?.series_title || '').trim();
  if (t && s && t.toLocaleLowerCase() !== s.toLocaleLowerCase()) return { title: t, series: s };
  return { title: t || s, series: '' };
}

/** The plan's own name: "ЦВЕТНИЦА · ВЕЛИКДЕН" (title, then series when it differs). */
export function planName(p) {
  const { title, series } = planNameParts(p);
  return series ? `${title} · ${series}` : title;
}
