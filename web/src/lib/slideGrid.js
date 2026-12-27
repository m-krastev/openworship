// Helpers for the console's slide grid (components/SlideGrid.svelte): the operator's List/Grid
// choice and card size per panel, arrow-key movement through the grid, and the cheap background
// a card is drawn on (a colour or one small still picture, never the full slide pipeline).

import { cssUrl } from './cssUrl.js';

export const SLIDE_VIEWS = ['list', 'grid'];
export const GRID_SIZES = ['s', 'm', 'l'];

const LS = 'ow_slides_';

/** A remembered choice for a panel ("preview" / "live"), or `fallback` when none or unknown. */
export function loadSlidePref(panel, what, allowed, fallback, storage = globalThis.localStorage) {
  try {
    const v = storage?.getItem(`${LS}${what}_${panel}`);
    return allowed.includes(v) ? v : fallback;
  } catch {
    return fallback;
  }
}

export function saveSlidePref(panel, what, value, storage = globalThis.localStorage) {
  try {
    storage?.setItem(`${LS}${what}_${panel}`, value);
  } catch {
    /* private mode or storage full: the choice just isn't remembered */
  }
}

/**
 * Where a key moves the selection in a grid of `count` cards laid out `cols` per row, or null
 * when the key doesn't move it (or would leave the grid). Left/Right step one card, Up/Down one
 * row, Home/End go to the first/last card.
 */
export function gridMove(index, key, cols, count) {
  if (!count) return null;
  const c = Math.max(1, cols | 0);
  const i = Math.min(Math.max(index | 0, 0), count - 1);
  let next;
  switch (key) {
    case 'ArrowLeft':
      next = i - 1;
      break;
    case 'ArrowRight':
      next = i + 1;
      break;
    case 'ArrowUp':
      next = i - c;
      break;
    case 'ArrowDown':
      next = i + c;
      // Down from a row above a short last row lands on the last card, as in a file manager.
      if (next >= count && Math.floor(i / c) < Math.floor((count - 1) / c)) next = count - 1;
      break;
    case 'Home':
      next = 0;
      break;
    case 'End':
      next = count - 1;
      break;
    default:
      return null;
  }
  return next >= 0 && next < count && next !== i ? next : null;
}

/** How many columns a CSS grid element shows right now. */
export function gridColumns(el) {
  if (!el || typeof getComputedStyle !== 'function') return 1;
  const tracks = getComputedStyle(el).gridTemplateColumns;
  return tracks && tracks !== 'none' ? tracks.trim().split(/\s+/).length : 1;
}

/** Card pictures and theme stills come from the server at this width (its smallest cached size). */
export const CARD_PICTURE_WIDTH = 320;

const CARD_SHADE = 'rgba(0, 0, 0, 0.3)';

// A colour as themes have it: #rgb / #rgba / #rrggbb / #rrggbbaa (OpenLP and the theme editor
// write #RRGGBB), rgb()/rgba()/hsl()/hsla() with plain numbers, or a colour name.
const NUM = '[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:%|deg|grad|rad|turn)?';
const CSS_COLOR = new RegExp(
  `^(?:#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|(?:rgba?|hsla?)\\(\\s*${NUM}(?:\\s*[,/]?\\s*${NUM}){2,3}\\s*\\)|[a-z]{3,32})$`,
  'i'
);

/**
 * `value` when it is a plain CSS colour, else `fallback`. Theme colours come from theme files and
 * any console on the network; they go into an inline style, where anything else (a `;`, a
 * url(), a comment) could add CSS of its own.
 */
export function cssColor(value, fallback = '#000000') {
  const v = typeof value === 'string' ? value.trim() : '';
  // (No colour is longer; the cap also keeps the pattern quick on a long string.)
  return v.length <= 48 && CSS_COLOR.test(v) ? v : fallback;
}

/**
 * The CSS `background` of a text slide's card under `theme`: its colour, its gradient, or its
 * picture as a small cached still. A video theme shows its fallback colour: a card never plays
 * or decodes video.
 */
export function cardPicture(theme) {
  if (theme?.background_type !== 'image' || !theme.bg_url) return '';
  return `${theme.bg_url}${theme.bg_url.includes('?') ? '&' : '?'}w=${CARD_PICTURE_WIDTH}`;
}

/** `loaded`: its picture (cardPicture) is here; until then the theme's colour. */
export function cardBackground(theme, loaded = true) {
  if (!theme) return '#000000';
  const color = cssColor(theme.background_color);
  switch (theme.background_type) {
    case 'image':
      if (!theme.bg_url || !loaded) return color;
      // A light shade over the picture keeps the small text readable without a text shadow
      // (shadows are slow to draw without a GPU).
      return `linear-gradient(${CARD_SHADE}, ${CARD_SHADE}), ${color} ${cssUrl(cardPicture(theme))} center / cover no-repeat`;
    case 'gradient': {
      const a = cssColor(theme.background_start_color, color);
      const b = cssColor(theme.background_end_color, color);
      if (theme.background_direction === 'circular') return `radial-gradient(circle, ${a}, ${b})`;
      const dir =
        { horizontal: '90deg', leftTop: '135deg', leftBottom: '45deg' }[theme.background_direction] || '180deg';
      return `linear-gradient(${dir}, ${a}, ${b})`;
    }
    default:
      return color;
  }
}

/** The text colour of a card under `theme` (white when there is none). */
export function cardTextColor(theme) {
  return cssColor(theme?.font_main_color, '#ffffff');
}

/** The file name at the end of a Windows or POSIX path. */
export function baseName(path) {
  return String(path || '').split(/[\\/]/).pop() || '';
}

// ---- Card text drawn like the projector draws it ----------------------------------------------
// A card is the slide at a small size: the theme's text box, alignment, font, weight and line
// spacing, scaled to the card's width (CSS container units, 1cqw = 1% of the card's width). The
// projector's own text size is often too small to read on a card, so a card may draw it larger,
// but only as far as the text still fits the theme's box: an estimate from the character counts,
// no measuring (a whole service of cards must stay cheap on an old laptop).

/** The largest card text, in cqw (about 12 px on the Show layout's medium cards at 1280x800). */
export const CARD_TEXT_MAX = 8.5;
/** Average character width as a share of the font size (bold Cyrillic and Latin). */
const CHAR_WIDTH = 0.56;
/** How much of a wrapped line its words fill, on average. */
const WRAPPED = 0.82;

/** The theme's main text box and text style on a card (OpenLP's 1920x1080 geometry). */
export function cardTextBox(theme) {
  const x = theme ? Number(theme.font_main_x) || 0 : 80;
  const y = theme ? Number(theme.font_main_y) || 0 : 60;
  const w = theme?.font_main_width > 0 ? theme.font_main_width : 1760;
  const h = theme?.font_main_height > 0 ? theme.font_main_height : 920;
  const pt = theme?.font_main_size > 0 ? theme.font_main_size : 54;
  const align = !theme
    ? 'center'
    : ({ 0: 'left', 1: 'right', 3: 'justify' }[theme.horizontal_align] ?? 'center');
  // "safe": text that runs over the box is cut at the bottom, never above the top.
  const valign = !theme ? 'safe center' : ({ 0: 'flex-start', 2: 'safe flex-end' }[theme.vertical_align] ?? 'safe center');
  return {
    // Position in % of the card (left/width of its width, top/height of its height).
    left: (x / 1920) * 100,
    top: (y / 1080) * 100,
    width: (w / 1920) * 100,
    height: (h / 1080) * 100,
    // The box's height and the theme's text size in cqw (both measured against the card's width).
    heightCqw: (h / 1920) * 100,
    size: ((pt * 4) / 3 / 1920) * 100,
    lineHeight: theme ? (100 + (Number(theme.font_main_line_adjustment) || 0)) / 100 : 1.2,
    align,
    valign,
    family: theme?.font_main_name ? `"${String(theme.font_main_name).replace(/["\\]/g, '')}", ` : '',
    weight: !theme || theme.font_main_bold ? 700 : 400,
    italic: !!theme?.font_main_italics
  };
}

/** CSS custom properties for a grid's cards under `box` (set once on the grid). */
export function cardTextVars(box) {
  return [
    `--tx-l: ${box.left.toFixed(2)}%`,
    `--tx-t: ${box.top.toFixed(2)}%`,
    `--tx-w: ${box.width.toFixed(2)}%`,
    `--tx-h: ${box.height.toFixed(2)}%`,
    `--tx-a: ${box.align}`,
    `--tx-v: ${box.valign}`,
    `--tx-f: ${box.family}`,
    `--tx-wt: ${box.weight}`,
    `--tx-i: ${box.italic ? 'italic' : 'normal'}`,
    `--tx-lh: ${box.lineHeight}`
  ].join('; ');
}

/** The lengths of a card text's lines, for cardFontSize. */
export function lineLengths(text) {
  return String(text || '')
    .split('\n')
    .map((l) => l.length);
}

/**
 * The text size of a card, in cqw: the theme's own size, or larger (at most CARD_TEXT_MAX) as long
 * as lines of `lens` characters still fit the box when wrapped.
 */
export function cardFontSize(lens, box) {
  if (box.size >= CARD_TEXT_MAX) return box.size;
  const fits = (s) => {
    const perLine = Math.max(1, box.width / (CHAR_WIDTH * s));
    let lines = 0;
    for (const n of lens) lines += n <= perLine ? 1 : Math.ceil(n / (perLine * WRAPPED));
    return lines * s * box.lineHeight <= box.heightCqw;
  };
  for (let s = CARD_TEXT_MAX; s > box.size; s *= 0.92) if (fits(s)) return Math.round(s * 100) / 100;
  return Math.round(box.size * 100) / 100;
}

/**
 * A slide's text as parts for a card: plain text, and the superscript verse numbers of Bible
 * slides ({su}…{/su}) marked `sup`. Other formatting tags are dropped (see stripOpenLpTags).
 */
export function cardTextParts(text, strip) {
  const marked = String(text || '').replace(/\{su\}([\s\S]*?)\{\/su\}/gi, '\u0001$1\u0002');
  const plain = strip(marked);
  const parts = [];
  for (const piece of plain.split(/(\u0001[^\u0002]*\u0002)/)) {
    if (!piece) continue;
    if (piece.startsWith('\u0001')) parts.push({ sup: true, t: piece.slice(1, -1) });
    else parts.push({ sup: false, t: piece });
  }
  return parts;
}
