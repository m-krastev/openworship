// The console's own text: its size and its font (Settings > General). Kept in the browser and not
// with the other settings: it is about this computer's screen. The slides have their themes' fonts.

/** In pixels, that of most of the text (--text-md in tokens.css); the others go with it. */
export const TEXT_SIZE = { normal: 14, least: 10, most: 24 };

const KEYS = { size: 'ow_ui_text_size', font: 'ow_ui_font' };

function tidy({ size, font }) {
  const n = Math.round(Number(size));
  return {
    size: n ? Math.min(TEXT_SIZE.most, Math.max(TEXT_SIZE.least, n)) : TEXT_SIZE.normal,
    font: String(font ?? '').replace(/["\\;{}]/g, '')
  };
}

/** { size, font }; the font '' is the system's own. */
export function loadUiText(storage = globalThis.localStorage) {
  try {
    return tidy({ size: storage?.getItem(KEYS.size), font: storage?.getItem(KEYS.font) });
  } catch {
    return tidy({});
  }
}

/** Kept for the next time, and shown at once. */
export function changeUiText(change, storage = globalThis.localStorage) {
  const now = tidy({ ...loadUiText(storage), ...change });
  try {
    for (const what of Object.keys(KEYS)) storage?.setItem(KEYS[what], String(now[what]));
  } catch {
    // private window: until the page is loaded again
  }
  showUiText(now);
  return now;
}

export function showUiText({ size, font } = loadUiText(), style = document.documentElement.style) {
  if (size === TEXT_SIZE.normal) style.removeProperty('--ui-scale');
  else style.setProperty('--ui-scale', size / TEXT_SIZE.normal);
  if (font) style.setProperty('--font-ui', `"${font}", system-ui, sans-serif`);
  else style.removeProperty('--font-ui');
}

/** Of the fonts on OpenWorship's computer, those that this one has too: its letters are then drawn
    in them, and not in the browser's own. */
export function onlyHere(fonts, ctx = document.createElement('canvas').getContext('2d')) {
  const wide = (family) => {
    ctx.font = `72px ${family}`;
    return ctx.measureText('mmmwwwiiiЩЩЩ@#1').width;
  };
  const own = ['monospace', 'serif'].map((f) => [f, wide(f)]);
  return fonts.filter((name) => own.some(([f, w]) => wide(`"${name.replace(/["\\]/g, '')}", ${f}`) !== w));
}
