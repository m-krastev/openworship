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
export function cardBackground(theme) {
  if (!theme) return '#000000';
  const color = cssColor(theme.background_color);
  switch (theme.background_type) {
    case 'image':
      if (!theme.bg_url) return color;
      // A light shade over the picture keeps the small text readable without a text shadow
      // (shadows are slow to draw without a GPU).
      return `linear-gradient(${CARD_SHADE}, ${CARD_SHADE}), ${color} ${cssUrl(`${theme.bg_url}${theme.bg_url.includes('?') ? '&' : '?'}w=${CARD_PICTURE_WIDTH}`)} center / cover no-repeat`;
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
