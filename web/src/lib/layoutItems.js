// Positioned items on the projector picture: text, countdown, clock, picture and ticker, used
// by slide layouts (items on one verse of a song or one custom slide) and overlays (named sets
// of items switched on and off live). The model and its limits are the server's too
// (src/overlays.rs normalises everything it stores the same way).
//
// Geometry is in percent of a 16:9 canvas (x, w of its width; y, h of its height). Font size,
// padding and corner radius are in percent of the canvas height, so an item looks the same on
// the projector, in the console's monitors and in the editor.

export const ITEM_TYPES = ['text', 'countdown', 'clock', 'image', 'ticker'];
export const MAX_ITEMS = 40;
export const MAX_TEXT = 2000;
export const MAX_NAME = 80;
export const MAX_PATH = 1024;
/** Smallest width / height of an item, in percent of the canvas. */
export const MIN_SIZE = 1;
export const ALIGNS = ['left', 'center', 'right'];
export const COUNTDOWN_MODES = ['time', 'duration'];
export const COUNTDOWN_FORMATS = ['mm:ss', 'h:mm:ss'];
export const AT_ZERO = ['hide', 'zero', 'text'];
export const IMAGE_FITS = ['contain', 'cover'];
export const MAX_DURATION = 24 * 3600;
export const IMAGE_EXTENSIONS = ['jpg', 'jpeg', 'png', 'gif', 'bmp', 'webp'];
/** A time of day further back than this when the countdown starts means that time tomorrow. */
export const TOMORROW_AFTER_MS = 12 * 3600 * 1000;

export const DEFAULT_STYLE = Object.freeze({
  font_size: 6,
  color: '#ffffff',
  background: '#000000',
  background_opacity: 0,
  align: 'center',
  weight: 700,
  padding: 1,
  radius: 0,
  opacity: 1
});

const DEFAULT_COUNTDOWN = Object.freeze({
  mode: 'duration',
  time: '10:00',
  duration: 300,
  format: 'mm:ss',
  at_zero: 'zero',
  zero_text: ''
});

const round2 = (v) => Math.round(v * 100) / 100;

/** `v` as a number in [lo, hi] (2 decimals), or `dflt` when it isn't a number. */
export function clampNum(v, lo, hi, dflt) {
  const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() !== '' ? Number(v) : NaN;
  if (!Number.isFinite(n)) return dflt;
  return round2(Math.min(hi, Math.max(lo, n)));
}

const oneOf = (v, list, dflt) => (list.includes(v) ? v : dflt);

/** #rgb, #rgba, #rrggbb or #rrggbbaa: the only colours that reach an inline style. */
export function validColor(s) {
  return typeof s === 'string' && /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(s);
}

/** At most `max` characters (whole characters, not UTF-16 halves). */
export function cutText(s, max = MAX_TEXT) {
  if (typeof s !== 'string') return '';
  const chars = Array.from(s);
  return chars.length > max ? chars.slice(0, max).join('') : s;
}

export function validId(id) {
  return typeof id === 'string' && /^[A-Za-z0-9_-]{1,40}$/.test(id);
}

export function newId(prefix = 'i') {
  let r = '';
  for (let i = 0; i < 10; i++) r += Math.floor(Math.random() * 36).toString(36);
  return `${prefix}${Date.now().toString(36)}${r}`.slice(0, 40);
}

/** "10:00", "9:30" or "18:45:30" -> [h, m, s]; null when it isn't a time of day. */
export function parseTimeOfDay(s) {
  const m = typeof s === 'string' ? s.trim().match(/^(\d{1,2}):(\d{2})(?::(\d{2}))?$/) : null;
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  const sec = m[3] == null ? 0 : Number(m[3]);
  if (h > 23 || min > 59 || sec > 59) return null;
  return [h, min, sec];
}

export function isPicturePath(p) {
  if (typeof p !== 'string') return false;
  const dot = p.lastIndexOf('.');
  return dot > 0 && IMAGE_EXTENSIONS.includes(p.slice(dot + 1).toLowerCase());
}

export function normalizeStyle(s = {}) {
  const d = DEFAULT_STYLE;
  s = s && typeof s === 'object' ? s : {};
  return {
    font_size: clampNum(s.font_size, 0.5, 50, d.font_size),
    color: validColor(s.color) ? s.color : d.color,
    background: validColor(s.background) ? s.background : d.background,
    background_opacity: clampNum(s.background_opacity, 0, 1, d.background_opacity),
    align: oneOf(s.align, ALIGNS, d.align),
    weight: Math.round(clampNum(s.weight, 100, 900, d.weight) / 100) * 100,
    padding: clampNum(s.padding, 0, 20, d.padding),
    radius: clampNum(s.radius, 0, 50, d.radius),
    opacity: clampNum(s.opacity, 0, 1, d.opacity)
  };
}

/** A rectangle kept on the canvas: at least MIN_SIZE wide and high, never past an edge. */
export function clampRect(r) {
  const w = clampNum(r?.w, MIN_SIZE, 100, 30);
  const h = clampNum(r?.h, MIN_SIZE, 100, 15);
  return { x: clampNum(r?.x, 0, round2(100 - w), 0), y: clampNum(r?.y, 0, round2(100 - h), 0), w, h };
}

/**
 * An item as the server would store it: numbers clamped, colours and choices checked, text
 * cut, only the settings of its own type kept. Null for an unknown type (or a picture path
 * that isn't a picture).
 */
export function normalizeItem(raw) {
  if (!raw || typeof raw !== 'object' || !ITEM_TYPES.includes(raw.type)) return null;
  const type = raw.type;
  const item = {
    id: validId(raw.id) ? raw.id : newId(),
    type,
    ...clampRect(raw),
    style: normalizeStyle(raw.style),
    text: cutText(raw.text ?? '')
  };
  if (type === 'countdown') {
    const c = raw.countdown && typeof raw.countdown === 'object' ? raw.countdown : {};
    const d = DEFAULT_COUNTDOWN;
    item.countdown = {
      mode: oneOf(c.mode, COUNTDOWN_MODES, d.mode),
      time: parseTimeOfDay(c.time) ? String(c.time).trim() : d.time,
      duration: Math.round(clampNum(c.duration, 1, MAX_DURATION, d.duration)),
      format: oneOf(c.format, COUNTDOWN_FORMATS, d.format),
      at_zero: oneOf(c.at_zero, AT_ZERO, d.at_zero),
      zero_text: cutText(c.zero_text ?? '')
    };
  } else if (type === 'clock') {
    item.clock = { seconds: !!raw.clock?.seconds };
  } else if (type === 'image') {
    const path = typeof raw.image?.path === 'string' ? raw.image.path : '';
    if (path.length > MAX_PATH || (path && !isPicturePath(path))) return null;
    item.image = { path, fit: oneOf(raw.image?.fit, IMAGE_FITS, 'contain') };
  } else if (type === 'ticker') {
    item.ticker = { speed: clampNum(raw.ticker?.speed, 1, 50, 8), loop: raw.ticker?.loop !== false };
  }
  return item;
}

/** A list of items for saving: unknown ones left out, at most MAX_ITEMS, ids unique. */
export function normalizeItems(list) {
  const out = [];
  const seen = new Set();
  for (const raw of Array.isArray(list) ? list : []) {
    const it = normalizeItem(raw);
    if (!it) continue;
    if (seen.has(it.id)) it.id = newId();
    seen.add(it.id);
    out.push(it);
    if (out.length >= MAX_ITEMS) break;
  }
  return out;
}

export function normalizeOverlay(raw) {
  return {
    id: validId(raw?.id) ? raw.id : newId('o'),
    name: cutText(String(raw?.name ?? '').trim(), MAX_NAME),
    items: normalizeItems(raw?.items),
    obs: !!raw?.obs,
    hide_when_done: !!raw?.hide_when_done
  };
}

/** A new item of a type, placed where items of that type usually go. */
export function newItem(type, text = '') {
  const base = (rect, style = {}, extra = {}) =>
    normalizeItem({ id: newId(), type, ...rect, style: { ...DEFAULT_STYLE, ...style }, text, ...extra });
  switch (type) {
    case 'text':
      return base({ x: 20, y: 40, w: 60, h: 16 });
    case 'countdown':
      return base({ x: 30, y: 38, w: 40, h: 22 }, { font_size: 12 }, { countdown: { ...DEFAULT_COUNTDOWN } });
    case 'clock':
      return base({ x: 80, y: 3, w: 17, h: 9 }, { font_size: 5, background_opacity: 0.35, radius: 1 }, { clock: { seconds: false } });
    case 'image':
      return base({ x: 74, y: 4, w: 22, h: 22 }, {}, { image: { path: '', fit: 'contain' } });
    case 'ticker':
      return base({ x: 0, y: 90, w: 100, h: 8 }, { font_size: 4.5, background_opacity: 0.6, align: 'left', weight: 600 }, { ticker: { speed: 8, loop: true } });
    default:
      return null;
  }
}

// --- Countdown and clock ---

const pad2 = (n) => String(n).padStart(2, '0');

/** Seconds as "mm:ss" (minutes past 59 keep counting: "75:00") or "h:mm:ss". */
export function formatDuration(secs, format = 'mm:ss') {
  const s = Math.max(0, Math.floor(secs));
  if (format === 'h:mm:ss') return `${Math.floor(s / 3600)}:${pad2(Math.floor((s % 3600) / 60))}:${pad2(s % 60)}`;
  return `${pad2(Math.floor(s / 60))}:${pad2(s % 60)}`;
}

/** The moment (ms) a time of day means for a countdown started at `sinceMs`: that time on the
    same day, or the next day when it was over 12 hours earlier (23:00 -> 00:30). The next day
    is the next calendar day at that local time, not 24 hours on: a day with a clock change
    has 23 or 25 hours. */
export function timeOfDayTarget(time, sinceMs) {
  const t = parseTimeOfDay(time);
  if (!t) return null;
  const d = new Date(sinceMs);
  d.setHours(t[0], t[1], t[2], 0);
  if (d.getTime() < sinceMs - TOMORROW_AFTER_MS) {
    d.setDate(d.getDate() + 1);
    d.setHours(t[0], t[1], t[2], 0);
  }
  return d.getTime();
}

/** When a countdown reaches zero: a duration counts from `sinceMs` (when it was shown). */
export function countdownTarget(cd, sinceMs) {
  if (!cd) return null;
  if (cd.mode === 'time') return timeOfDayTarget(cd.time, sinceMs);
  return sinceMs + Math.max(1, Number(cd.duration) || 0) * 1000;
}

/** Whole seconds left, rounded up: 00:01 until the very moment, then 00:00. */
export function secondsLeft(targetMs, nowMs) {
  return Math.max(0, Math.ceil((targetMs - nowMs) / 1000));
}

/** `text` with {time} replaced; text without {time} gets the time after it; no text is the time. */
export function fillTime(text, time) {
  const s = typeof text === 'string' ? text : '';
  if (!s.trim()) return time;
  if (s.includes('{time}')) return s.split('{time}').join(time);
  return `${s} ${time}`;
}

/** What a countdown item shows now, or null when it shows nothing (ended, "hide"). */
export function countdownText(item, sinceMs, nowMs) {
  const cd = item?.countdown;
  const target = countdownTarget(cd, sinceMs);
  if (target == null) return null;
  const left = secondsLeft(target, nowMs);
  if (left > 0) return fillTime(item.text, formatDuration(left, cd.format));
  if (cd.at_zero === 'hide') return null;
  if (cd.at_zero === 'text') return cd.zero_text?.trim() ? cd.zero_text : null;
  return fillTime(item.text, formatDuration(0, cd.format));
}

/** 24-hour clock text ("09:05" / "09:05:07"), with {time} filled like a countdown's. */
export function clockText(item, nowMs) {
  const d = new Date(nowMs);
  const time = `${pad2(d.getHours())}:${pad2(d.getMinutes())}${item?.clock?.seconds ? `:${pad2(d.getSeconds())}` : ''}`;
  return fillTime(item?.text, time);
}

/** When the last countdown of a set of items ends (ms), or null when it has none. */
export function itemsEndMs(items, sinceMs) {
  let end = null;
  for (const it of items || []) {
    if (it?.type !== 'countdown') continue;
    const t = countdownTarget(it.countdown, sinceMs);
    if (t != null && (end == null || t > end)) end = t;
  }
  return end;
}

/** An active overlay is drawn unless it hides itself at the end of its countdown and that came. */
export function overlayShown(ov, nowMs) {
  if (!ov?.hide_when_done) return true;
  const end = itemsEndMs(ov.items, ov.since_ms ?? 0);
  return end == null || nowMs < end;
}

/** Items whose text changes with time (they need the screen's one-second tick). */
export function needsTick(items) {
  return (items || []).some((it) => it?.type === 'countdown' || it?.type === 'clock');
}

/**
 * When the next item's text changes (ms, on the same clock as `nowMs`), or null when nothing
 * will change any more: every countdown has reached zero and there is no clock. A countdown
 * changes when its whole seconds left go down (they round up, so the last change is at its
 * target); a clock every second, or every minute without seconds. `running` is false where
 * durations don't run down (Preview, the editor: `sinceMs` is "now" there).
 */
export function nextChangeMs(items, sinceMs, nowMs, running = true) {
  let next = null;
  const take = (t) => {
    if (t > nowMs && (next == null || t < next)) next = t;
  };
  for (const it of items || []) {
    if (it?.type === 'clock') {
      const step = it.clock?.seconds ? 1000 : 60000;
      take(nowMs - (((nowMs % step) + step) % step) + step);
    } else if (it?.type === 'countdown') {
      const cd = it.countdown;
      if (!cd || (cd.mode !== 'time' && !running)) continue;
      const target = countdownTarget(cd, sinceMs);
      if (target == null) continue;
      const left = secondsLeft(target, nowMs);
      if (left > 0) take(target - (left - 1) * 1000);
    }
  }
  return next;
}

/** Seconds a ticker takes to cross its box once: from just off its right edge until the text
    has left on the left. `speed` is in percent of the canvas width per second. */
export function tickerSeconds(boxPx, textPx, speed, canvasPx = 1920) {
  const perSec = (Math.max(1, Number(speed) || 8) / 100) * canvasPx;
  return Math.max(1, round2((Math.max(0, boxPx) + Math.max(0, textPx)) / perSec));
}

/**
 * A ticker's run on its box (all in px of the 1920x1080 stage): the text starts just past the
 * box's right edge and, looping, goes until it has left past the left edge; the box clips at
 * its padding edge, so both ends reach through the padding. Run once (no loop), it stops where
 * it can be read: at the start of the box, or for text longer than the box with its end at the
 * right. `boxPx` is the width inside the padding; the text sits at its left before it moves.
 */
export function tickerRun(boxPx, padPx, textPx, speed, loop = true, canvasPx = 1920) {
  const box = Math.max(0, boxPx);
  const pad = Math.max(0, padPx);
  const text = Math.max(0, textPx);
  const from = round2(box + pad);
  const to = round2(loop ? -(text + pad) : Math.min(0, box - text));
  const perSec = (Math.max(1, Number(speed) || 8) / 100) * canvasPx;
  return { from, to, secs: Math.max(1, round2((from - to) / perSec)) };
}

// --- Drawing ---

/** "#rgb[a]" / "#rrggbb[aa]" and an opacity -> "rgba(r, g, b, a)" (transparent when invalid). */
export function rgba(color, alpha = 1) {
  if (!validColor(color)) return 'transparent';
  let h = color.slice(1);
  if (h.length <= 4) h = [...h].map((c) => c + c).join('');
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
  const own = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
  const a = Math.round(Math.min(1, Math.max(0, alpha * own)) * 1000) / 1000;
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

/** Canvas height the item layer is drawn at (the 1920x1080 stage SlideCanvas scales). */
export const CANVAS_W = 1920;
export const CANVAS_H = 1080;

/** Inline style of an item's box on the 1920x1080 stage. Only checked values get in. */
export function itemBoxStyle(item) {
  const s = normalizeStyle(item?.style);
  const r = clampRect(item);
  const px = (pct) => `${round2((pct / 100) * CANVAS_H)}px`;
  const justify = s.align === 'left' ? 'flex-start' : s.align === 'right' ? 'flex-end' : 'center';
  return [
    `left: ${r.x}%`,
    `top: ${r.y}%`,
    `width: ${r.w}%`,
    `height: ${r.h}%`,
    `font-size: ${px(s.font_size)}`,
    `color: ${s.color}`,
    s.background_opacity > 0 ? `background: ${rgba(s.background, s.background_opacity)}` : '',
    `text-align: ${s.align}`,
    `justify-content: ${justify}`,
    `font-weight: ${s.weight}`,
    `padding: ${px(s.padding)}`,
    s.radius > 0 ? `border-radius: ${px(s.radius)}` : '',
    s.opacity < 1 ? `opacity: ${s.opacity}` : ''
  ]
    .filter(Boolean)
    .join('; ');
}

/** Picture width to ask the server for (its cached sizes), for an item w% of the canvas wide. */
export function imageWidthFor(wPct, scale = 1) {
  const want = (wPct / 100) * CANVAS_W * scale;
  return [320, 640, 960, 1280, 1920].find((w) => w >= want) ?? 1920;
}

// --- Slide items: which slide an item set belongs to ---

/** The library slide a slide of a service item is (song id + OpenLP verse key, or custom
    slide id + slide index); null for slides that can't carry items (Bible, pictures, media,
    songs not in the library). Mirrors `slide_ref` in src/overlays.rs. */
export function slideRefFor(item, index) {
  const sl = item?.slides?.[index];
  if (!sl || item.source_id == null) return null;
  if (item.kind === 'song') {
    const key = typeof sl.openlp_key === 'string' ? sl.openlp_key.toLowerCase() : '';
    return /^[a-z0-9]{1,16}$/.test(key) ? { song_id: item.source_id, key } : null;
  }
  // (Changed for one service, the slides may have changed places: the id says which one it is, "custom-5-2~3".)
  if (item.kind === 'custom') return { custom_id: item.source_id, index: item.own_words ? Number(/-(\d+)(~\d+)?$/.exec(sl.id)?.[1] ?? index) : index };
  return null;
}

/** "song:336:v1" / "custom:12:0", for looking a slide up in the slide items index. */
export function slideRefKey(ref) {
  if (!ref) return '';
  return ref.song_id != null ? `song:${ref.song_id}:${ref.key}` : `custom:${ref.custom_id}:${ref.index}`;
}

/** The server's index ({ songs: { "336": ["v1"] }, custom: { "12": ["0"] } }) as a Set of
    slideRefKey strings. */
export function indexKeys(index) {
  const out = new Set();
  for (const [id, keys] of Object.entries(index?.songs || {})) for (const k of keys) out.add(`song:${id}:${k}`);
  for (const [id, keys] of Object.entries(index?.custom || {})) for (const k of keys) out.add(`custom:${id}:${k}`);
  return out;
}
