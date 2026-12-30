// The console's "Show" layout (ProPresenter / OS Presenter style: the whole service as one
// scrolling grid of slides) and the section jump bar it shares with the Classic layout.
// Plain functions so they can be tested with node:test; the state is in console/show.svelte.js,
// the markup in components/console/Show*.svelte.

import { sectionColor } from './chords.js';

export const LAYOUTS = ['classic', 'show'];
const LAYOUT_KEY = 'ow_console_layout';

/** This device's console layout: 'classic' (the OpenLP layout, the default) or 'show'. */
export function loadLayout(storage = globalThis.localStorage) {
  try {
    const v = storage?.getItem(LAYOUT_KEY);
    return LAYOUTS.includes(v) ? v : 'classic';
  } catch {
    return 'classic';
  }
}

export function saveLayout(value, storage = globalThis.localStorage) {
  if (!LAYOUTS.includes(value)) return;
  try {
    storage?.setItem(LAYOUT_KEY, value);
  } catch {
    /* private mode or storage full: the choice just isn't remembered */
  }
}

// Show layout splits, per device: how much of the left column the library takes (the service
// list has the rest), and how much of the middle column the preview area takes when it is open.
export const SPLITS = { library: 0.55, preview: 0.4 };
export const SPLIT_MIN = 0.2;
export const SPLIT_MAX = 0.8;
const SPLIT_KEY = (which) => `ow_show_split_${which}`;

/** A split share kept between SPLIT_MIN and SPLIT_MAX (both panes stay usable); NaN gives null. */
export function clampSplit(f) {
  const n = Number(f);
  if (!Number.isFinite(n)) return null;
  return Math.round(Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, n)) * 1000) / 1000;
}

export function loadSplit(which, storage = globalThis.localStorage) {
  const fallback = SPLITS[which] ?? 0.5;
  try {
    const v = storage?.getItem(SPLIT_KEY(which));
    return v == null ? fallback : (clampSplit(v) ?? fallback);
  } catch {
    return fallback;
  }
}

export function saveSplit(which, value, storage = globalThis.localStorage) {
  const v = clampSplit(value);
  if (v == null || !(which in SPLITS)) return;
  try {
    storage?.setItem(SPLIT_KEY(which), String(v));
  } catch {
    /* private mode or storage full: the split just isn't remembered */
  }
}

// Column widths, per device: px for the outer columns, a share (0-1) for Classic's Preview beside
// Live. Not chosen: the usual width, which is in the layout's own grid, as is the narrowest.
export const COLUMNS = ['classic_library', 'classic_preview', 'classic_service', 'show_left', 'show_live'];
const COLUMN_KEY = 'ow_console_columns';

/** A width as it is kept; null for what isn't one. */
export function cleanWidth(column, value) {
  if (!COLUMNS.includes(column) || typeof value !== 'number' || !Number.isFinite(value)) return null;
  if (column === 'classic_preview') return Math.round(Math.min(0.9, Math.max(0.1, value)) * 1000) / 1000;
  return Math.round(Math.min(1200, Math.max(100, value)));
}

export function loadWidths(storage = globalThis.localStorage) {
  try {
    const kept = JSON.parse(storage?.getItem(COLUMN_KEY) || '{}');
    return Object.fromEntries(COLUMNS.map((c) => [c, cleanWidth(c, kept?.[c])]).filter(([, v]) => v != null));
  } catch {
    return {};
  }
}

export function saveWidths(widths, storage = globalThis.localStorage) {
  try {
    storage?.setItem(COLUMN_KEY, JSON.stringify(widths));
  } catch {
    /* private mode or storage full: the widths just aren't remembered */
  }
}

/** Classic's columns, with a bar between two of them. The sides give way first, so that every
    toolbar stays whole on a small screen. */
export function classicColumns({ library, preview, live, service }, widths = {}) {
  const share = widths.classic_preview ?? 0.5;
  const cols = [];
  if (library) cols.push(`minmax(240px, ${widths.classic_library ?? 275}px)`);
  if (preview) cols.push(`minmax(min(280px, 22vw), ${live ? share : 1}fr)`);
  if (live) cols.push(`minmax(min(328px, 26vw), ${preview ? Math.round((1 - share) * 1000) / 1000 : 1}fr)`);
  if (service) cols.push(`minmax(220px, ${widths.classic_service ?? 300}px)`);
  return cols.join(' 8px ');
}

/**
 * The section buttons of an item, as ProPresenter's group buttons: one per section tag in order
 * of first appearance (V1, C1, V2, B1 ...), each with the first slide that has it. Tags are
 * compared as the server's /api/live/tag/{tag} compares them (ASCII upper case), so a button's
 * jump lands where its `index` says. Only songs have sections worth a bar; an item with fewer
 * than two sections gets none.
 */
export function sectionButtons(item) {
  if (item?.kind !== 'song') return [];
  const out = [];
  const seen = new Map();
  (item.slides ?? []).forEach((sl, index) => {
    const tag = String(sl?.tag ?? '').trim();
    if (!tag) return;
    const key = asciiUpper(tag);
    if (seen.has(key)) {
      seen.get(key).count++;
      return;
    }
    const b = { key, tag, index, count: 1, color: sectionColor(sl.section_type) };
    seen.set(key, b);
    out.push(b);
  });
  return out.length >= 2 ? out : [];
}

/** The section key (as in sectionButtons) of slide `index` of `item`, or ''. */
export function sectionKeyAt(item, index) {
  const tag = String(item?.slides?.[index]?.tag ?? '').trim();
  return tag ? asciiUpper(tag) : '';
}

/**
 * Which keyboard action reaches each section button: { sectionKey: actionId }. `actions` are the
 * shortcut actions that carry a `tag` (V1…V9, C, B, P, I, E). As the server matches them, an action
 * reaches the section whose tag is exactly its own, or else the one section whose tag starts with
 * it ("C" reaches C1 when the song has no other chorus). A key that could mean two sections
 * (C with C1 and C2) is shown on neither.
 */
export function sectionKeyActions(sections, actions) {
  const out = {};
  for (const a of actions ?? []) {
    if (!a?.tag) continue;
    const tag = asciiUpper(a.tag);
    const exact = sections.find((b) => b.key === tag);
    const hits = exact ? [exact] : sections.filter((b) => b.key.startsWith(tag));
    if (hits.length === 1 && !(hits[0].key in out)) out[hits[0].key] = a.id;
  }
  return out;
}

// Rust's to_ascii_uppercase: only a-z change (a Cyrillic tag stays as it is).
function asciiUpper(s) {
  return s.replace(/[a-z]+/g, (m) => m.toUpperCase());
}

/**
 * Which service row is live: the active service index when that row is the live item, else the
 * row holding the live item, else -1 (something from the library is live).
 */
export function liveServiceIndex(service, activeIndex, liveItem) {
  if (!liveItem || !Array.isArray(service)) return -1;
  if (activeIndex != null && service[activeIndex]?.id === liveItem.id) return activeIndex;
  return service.findIndex((it) => it?.id === liveItem.id);
}

// The same picture on the projector.
const sameSlide = (a, b) => !!a && !!b && a.tag === b.tag && (a.raw_text ?? a.text) === (b.raw_text ?? b.text) && a.image === b.image;

/**
 * Which slide of `item`, the live item as the service has it, is on the projector; -1 when none is.
 * The two can differ: Undo in the service leaves Live as it is.
 */
export function liveSlideIn(item, liveItem, slideIndex) {
  const on = liveItem?.slides?.[slideIndex];
  if (sameSlide(item?.slides?.[slideIndex], on)) return slideIndex;
  return item?.slides?.findIndex((s) => s.id === on?.id && sameSlide(s, on)) ?? -1;
}

/**
 * What a click on slide `slideIndex` of service row `row` does in the Show grid: step the live
 * item when that row is already live and Live has the same slide there, else put the row live at
 * that slide: what was clicked is what the hall sees.
 */
export function showClick(service, row, slideIndex, liveRow, liveItem) {
  const item = service?.[row];
  if (!item || slideIndex < 0 || slideIndex >= (item.slides?.length ?? 0)) return null;
  if (row === liveRow && sameSlide(item.slides[slideIndex], liveItem?.slides?.[slideIndex])) return { type: 'slide', index: slideIndex };
  return { type: 'live', item, index: slideIndex };
}

/**
 * What the Next key does from the live slide, as the server's live_next does it, and what "next
 * service item" does. `row` is the live row, `active` the server's row for the next item (they
 * differ while something from outside the service is live).
 *   key: 'slide'  the next slide of the live item
 *        'verse'  the Bible's next verse is added to the passage
 *        'start'  from the last slide back to the first
 *        'item'   on to the next service item
 *        'stay'   nothing: this is the last slide
 *        null     nothing is live
 *   card: { item, slide, index, row } the key brings, when it is known here
 *   item: { item, row, slide } the next service item, or null at the end
 */
export function whatNext(service, active, liveRow, liveItem, slideIndex, settings) {
  const slides = liveItem?.slides ?? [];
  const row = (active ?? -1) + 1;
  const next = service?.[row];
  const item = next ? { item: next, row, slide: next.slides?.[0] ?? null } : null;
  const same = (index) => ({ item: liveItem, slide: slides[index], index, row: liveRow });
  if (!liveItem) return { key: null, card: null, item };
  if (slideIndex + 1 < slides.length) return { key: 'slide', card: same(slideIndex + 1), item };
  const stays = { key: 'stay', card: null, item };
  if (liveItem.kind === 'bible' && (settings?.seamless_verse_stepping ?? true)) {
    return slides.at(-1)?.bible_meta ? { key: 'verse', card: null, item } : stays;
  }
  if (settings?.slide_wrap_mode === 'wrap' && slides.length > 1) return { key: 'start', card: same(0), item };
  if (settings?.slide_wrap_mode === 'next_item' && active != null && item) {
    return { key: 'item', card: item.slide && { item: next, slide: item.slide, index: 0, row }, item };
  }
  return stays;
}

/**
 * The theme name a service item is shown with, as the server's resolve_theme picks it: pictures
 * use their own theme (or none); at the Song level an item's existing theme wins; Bibles use the
 * Bible theme; everything else the default theme. `exists(name)` says whether a theme exists.
 */
export function itemThemeName(item, settings, exists = () => true) {
  const named = (n) => (n && exists(n) ? n : null);
  if (item && (item.kind === 'image' || item.kind === 'presentation')) return named(item.theme_name);
  if ((settings?.theme_level ?? 'song') === 'song') {
    const t = named(item?.theme_name);
    if (t) return t;
  }
  if (item?.kind === 'bible') {
    const t = named(settings?.bible_theme);
    if (t) return t;
  }
  return named(settings?.default_theme);
}

/**
 * Estimated height in px of one item's block in the Show grid (header + rows of 16:9 cards),
 * for `contain-intrinsic-size` while the block is off screen and not yet drawn. `width` is the
 * grid's inner width; `minCard` the narrowest card; card captions and paddings as SlideGrid
 * draws them.
 */
export function showBlockHeight(width, count, minCard, { gap = 8, pad = 8, head = 34, caption = 29 } = {}) {
  const n = Math.max(0, count | 0);
  if (!n) return head + 40;
  const inner = Math.max(minCard, (width || 0) - 2 * pad);
  const cols = Math.max(1, Math.floor((inner + gap) / (minCard + gap)));
  const cardW = (inner - (cols - 1) * gap) / cols;
  const cardH = (cardW - 8) * (9 / 16) + caption;
  const rows = Math.ceil(n / cols);
  return Math.round(head + 2 * pad + rows * cardH + (rows - 1) * gap);
}

/**
 * `next` with every part that equals the same part of `prev` replaced by `prev`'s object
 * (structural sharing, as React Query's replaceEqualDeep). Every WebSocket snapshot is a freshly
 * parsed copy of the whole state, so without this each Live step hands the console new service
 * items, settings and themes, and everything drawn from them (every card of the Show grid, the
 * Classic lists) is rebuilt although nothing in them changed. With it, only what really changed
 * gets a new object, and Svelte skips the rest by reference. Plain JSON values only (objects,
 * arrays, strings, numbers, booleans, null).
 */
export function keepEqual(prev, next) {
  if (prev === next) return prev;
  if (!prev || !next || typeof prev !== 'object' || typeof next !== 'object') return next;
  const arr = Array.isArray(next);
  if (arr !== Array.isArray(prev)) return next;
  let same = true;
  if (arr) {
    if (prev.length !== next.length) same = false;
    for (let i = 0; i < next.length; i++) {
      const v = keepEqual(prev[i], next[i]);
      if (v !== prev[i] || i >= prev.length) same = false;
      next[i] = v;
    }
    return same ? prev : next;
  }
  const keys = Object.keys(next);
  if (keys.length !== Object.keys(prev).length) same = false;
  for (const k of keys) {
    const had = Object.prototype.hasOwnProperty.call(prev, k);
    const v = had ? keepEqual(prev[k], next[k]) : next[k];
    if (!had || v !== prev[k]) same = false;
    next[k] = v;
  }
  return same ? prev : next;
}
