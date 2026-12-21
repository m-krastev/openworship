// Ready-made overlays ("props"): an announcement banner, a nursery or parking call, a logo in
// the corner, a countdown to the service, a name and title lower third. Each is an ordinary
// overlay (src/overlays.rs) the operator adjusts in the layout editor and then switches on and
// off; which outputs show it is set beside it (src/outputs.rs).
import { DEFAULT_STYLE, newId, normalizeOverlay, normalizeItem } from './layoutItems.js';

export const PROP_TEMPLATES = ['blank', 'banner', 'callout', 'logo', 'start', 'lower'];

const text = (rect, style, txt) => normalizeItem({ id: newId(), type: 'text', ...rect, style: { ...DEFAULT_STYLE, ...style }, text: txt });

/**
 * A new overlay from a template. `t` gives the texts in the operator's language (keys
 * prop_tpl_*, prop_*_text); `n` numbers the name when the plain one is taken.
 */
export function propFromTemplate(kind, t = (k) => k, taken = []) {
  const names = new Set(taken);
  const nameFor = (base) => {
    let name = base;
    for (let n = 2; names.has(name); n++) name = `${base} ${n}`;
    return name;
  };
  const make = (key, items, extra = {}) =>
    normalizeOverlay({ id: newId('o'), name: nameFor(t(key)), items, obs: false, hide_when_done: false, ...extra });
  switch (kind) {
    case 'banner':
      // A band across the bottom, over the lyrics' lower edge.
      return make('prop_tpl_banner', [
        text({ x: 0, y: 86, w: 100, h: 11 }, { font_size: 4.6, background: '#0b1f3a', background_opacity: 0.85, padding: 1.2, weight: 600 }, t('prop_banner_text'))
      ]);
    case 'callout':
      // Top right, red so it is noticed, small enough to leave the words readable.
      return make('prop_tpl_callout', [
        text({ x: 60, y: 3, w: 37, h: 13 }, { font_size: 3.6, background: '#b91c1c', background_opacity: 0.92, radius: 1.2, padding: 1, weight: 700 }, t('prop_callout_text'))
      ]);
    case 'logo':
      // A "bug": the picture is chosen in the editor.
      return make('prop_tpl_logo', [
        normalizeItem({ id: newId(), type: 'image', x: 87, y: 4, w: 10, h: 12, style: { ...DEFAULT_STYLE, opacity: 0.85 }, text: '', image: { path: '', fit: 'contain' } })
      ]);
    case 'start':
      // To a time of day; gone by itself at zero.
      return make(
        'prop_tpl_start',
        [
          normalizeItem({
            id: newId(),
            type: 'countdown',
            x: 15,
            y: 40,
            w: 70,
            h: 20,
            style: { ...DEFAULT_STYLE, font_size: 9, background_opacity: 0.45, radius: 2 },
            text: t('prop_start_text'),
            countdown: { mode: 'time', time: '10:00', duration: 300, format: 'mm:ss', at_zero: 'hide', zero_text: '' }
          })
        ],
        { hide_when_done: true }
      );
    case 'lower':
      return make('prop_tpl_lower', [
        text({ x: 5, y: 74, w: 48, h: 9 }, { font_size: 5, background: '#111827', background_opacity: 0.85, align: 'left', padding: 1.2, weight: 700 }, t('prop_lower_name')),
        text({ x: 5, y: 83, w: 48, h: 6 }, { font_size: 3.2, background: '#1d4ed8', background_opacity: 0.85, align: 'left', padding: 1, weight: 500 }, t('prop_lower_role'))
      ]);
    default:
      return make('prop_tpl_blank', []);
  }
}

/** Output names an overlay shows on, for its row: null = all of them. */
export function targetNames(ids, outputs) {
  if (!ids?.length) return null;
  const names = (outputs || []).filter((o) => ids.includes(o.id)).map((o) => o.name || o.id);
  return names.length ? names : null;
}
