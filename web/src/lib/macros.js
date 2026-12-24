// Pure helpers for the Macro Editor dialog and File → Recent Services menu.
import { tr } from './i18n.js';

export const MACRO_COLORS = [
  '#3b82f6',
  '#8b5cf6',
  '#10b981',
  '#ef4444',
  '#f59e0b',
  '#06b6d4',
  '#ec4899',
  '#64748b'
];

export const MASK_MODES = ['normal', 'black', 'theme', 'desktop', 'clear_text'];

export const MACRO_ACTION_TYPES = [
  'set_mask',
  'clear_text',
  'clear_media',
  'clear_props',
  'clear_all',
  'set_logo',
  'clear_countdown',
  'mpv_fade_out',
  'mpv_fade_in',
  'mpv_stop'
];

/** Default MacroAction payload matching Rust's serde tag="type", rename_all="snake_case". */
export function defaultAction(type) {
  switch (type) {
    case 'set_mask':
      return { type: 'set_mask', mode: 'normal' };
    case 'set_logo':
      return { type: 'set_logo', visible: true };
    case 'mpv_fade_out':
      return { type: 'mpv_fade_out', duration_ms: 1500 };
    case 'mpv_fade_in':
      return { type: 'mpv_fade_in', duration_ms: 1500, target_volume: 100 };
    case 'clear_text':
    case 'clear_media':
    case 'clear_props':
    case 'clear_all':
    case 'clear_countdown':
    case 'mpv_stop':
      return { type };
    default:
      return { type: 'clear_text' };
  }
}

/** Return a new actions array with the item at `index` moved by `delta` (-1 or +1). */
export function moveStep(actions, index, delta) {
  const list = Array.isArray(actions) ? actions.slice() : [];
  const next = index + delta;
  if (index < 0 || index >= list.length || next < 0 || next >= list.length) return list;
  const [item] = list.splice(index, 1);
  list.splice(next, 0, item);
  return list;
}

/** A macro's name: a built-in's in the console's language, until the user names it otherwise. */
export function macroName(m, lang) {
  const key = `macro_${m.id}`;
  return m.name === tr('en', key) ? tr(lang, key) : m.name;
}

/** Clean and validate a macro draft before sending to POST/PUT /api/macros. */
export function normalizeMacroDraft(draft) {
  const name = String(draft?.name || '').trim();
  const rawColor = String(draft?.color || '').trim();
  const color = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(rawColor) ? rawColor : MACRO_COLORS[0];
  const actions = (Array.isArray(draft?.actions) ? draft.actions : []).map((a) => {
    if (!a || typeof a !== 'object') return { type: 'clear_text' };
    if (a.type === 'set_mask') {
      const mode = MASK_MODES.includes(a.mode) ? a.mode : 'normal';
      return { type: 'set_mask', mode };
    }
    if (a.type === 'set_logo') {
      return { type: 'set_logo', visible: Boolean(a.visible) };
    }
    if (a.type === 'mpv_fade_out') {
      const duration_ms = Math.max(0, Math.min(60000, Math.round(Number(a.duration_ms) || 0)));
      return { type: 'mpv_fade_out', duration_ms };
    }
    if (a.type === 'mpv_fade_in') {
      const duration_ms = Math.max(0, Math.min(60000, Math.round(Number(a.duration_ms) || 0)));
      const target_volume = Math.max(0, Math.min(100, Math.round(Number(a.target_volume) || 0)));
      return { type: 'mpv_fade_in', duration_ms, target_volume };
    }
    if (a.type === 'set_background') {
      return {
        type: 'set_background',
        kind: a.kind || 'gradient',
        value: String(a.value || ''),
        dim: Math.max(0, Math.min(100, Math.round(Number(a.dim) || 0)))
      };
    }
    return { type: a.type };
  });
  return { name, color, actions };
}

/** Display label for a RecentService entry (strips .osz/.oszl extension when present). */
export function recentServiceLabel(entry) {
  const raw = String(entry?.name || entry?.path || '').trim();
  if (!raw) return '';
  const base = raw.split(/[/\\]/).pop() || raw;
  return base.replace(/\.oszl?$/i, '') || base;
}

/** Short parent folder name for a RecentService path (for subtle context in the menu). */
export function recentServiceDir(path) {
  const parts = String(path || '').split(/[/\\]/).filter(Boolean);
  if (parts.length < 2) return '';
  return parts[parts.length - 2];
}
