/**
 * Options and text layout for the OBS page (/obs). Options come from the page address, e.g.
 * /obs?box=1&pos=top&size=6&align=left&ref=0&lines=2 (documented in the README, "OBS").
 */
export function parseObsOptions(search = '') {
  const q = new URLSearchParams(search);
  const pick = (key, allowed, fallback) => {
    const v = (q.get(key) || '').toLowerCase();
    return allowed.includes(v) ? v : fallback;
  };
  const yes = (key, fallback) => {
    const v = q.get(key);
    if (v == null || v === '') return fallback;
    return !['0', 'false', 'no', 'off'].includes(v.toLowerCase());
  };
  const num = (key, min, max) => {
    const n = Number.parseFloat(q.get(key) ?? '');
    return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : null;
  };
  const lines = num('lines', 0, 12);
  return {
    pos: pick('pos', ['bottom', 'top', 'middle'], 'bottom'),
    align: pick('align', ['center', 'left', 'right'], 'center'),
    // Text height in % of the source's height (vh); null = the stylesheet's default.
    size: num('size', 1, 25),
    box: yes('box', false),
    ref: yes('ref', true),
    // At most this many lines (0 = as many as the slide has).
    lines: lines == null ? 0 : Math.round(lines)
  };
}

/** Is there a slide with words live (not a picture, presentation page, video or web page)? */
export function slideHasWords(item, slide) {
  if (!item || !slide || slide.image) return false;
  return !['media', 'image', 'presentation', 'web'].includes(item.kind) && !!(slide.text || '').trim();
}

/**
 * The slide's lines (still with OpenLP formatting tags), at most `maxLines` of them: when a
 * slide has more, neighbouring lines are joined with a space, so no words are ever dropped.
 */
export function fitLines(text, maxLines = 0) {
  const lines = String(text || '')
    .replace(/\{br\}|\[---\]|\[--\}\{--\]/g, '\n') // line break tag, OpenLP's split markers
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (!maxLines || lines.length <= maxLines) return lines;
  const out = [];
  let i = 0;
  for (let g = maxLines; g > 0; g--) {
    const take = Math.ceil((lines.length - i) / g);
    out.push(lines.slice(i, i + take).join(' '));
    i += take;
  }
  return out;
}
