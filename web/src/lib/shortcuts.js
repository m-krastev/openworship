// Configurable keyboard shortcuts for the console, like OpenLP's Settings → Configure Shortcuts.
//
// Every action has up to two keys, a primary and an alternate (OpenLP keeps two per action too).
// A key is stored as a string such as "Ctrl+Shift+ArrowRight", "PageDown", "X", "." or "F7":
// modifiers first, always in the order Ctrl, Alt, Shift, then the key. "Ctrl" means Ctrl on
// Windows/Linux and also Cmd on a Mac. Only the actions the operator changed are saved, in
// AppSettings.shortcuts as { actionId: [primary, alternate] } ("" = no key).
//
// Letters and digits are recognised by the key's position (event.code) whenever the layout
// doesn't give a Latin letter or digit, so with a Bulgarian (Cyrillic) layout the key labelled
// "C"/"С" still jumps to the chorus. On a Latin layout the letter printed on the key counts.
//
// Punctuation counts as the character the key types, as in OpenLP. On the Bulgarian BDS layout
// "." is on the Equal key and "," on the Q key, so those are Blank and Ctrl+, there. A key that
// types a letter where a US keyboard has punctuation also counts as that punctuation: BDS types
// "л" on the Period key, and presentation clickers send exactly that key for "blank screen", so
// it must stay Blank whatever the layout ("б" on the Slash key is "/", which nothing uses).

/** Categories in the order the dialog shows them (labels are i18n keys). */
export const SHORTCUT_CATEGORIES = [
  { id: 'file', label: 'menu_file' },
  { id: 'tools', label: 'menu_tools' },
  { id: 'settings', label: 'menu_settings' },
  { id: 'preview', label: 'sc_cat_preview' },
  { id: 'live', label: 'sc_cat_live' },
  { id: 'tags', label: 'sc_cat_tags' },
  { id: 'service', label: 'sc_cat_service' }
];

// fields: may also fire while typing in a text field (only ever with Ctrl/Alt held or on an F-key).
// modals: opens a dialog of its own, and may also fire while that dialog (and no other) is open,
//   so Ctrl+K closes Quick Search again. Nothing ever fires behind another dialog.
// These defaults are exactly the keys the console had before shortcuts became configurable.
export const SHORTCUT_ACTIONS = [
  { id: 'open_service', cat: 'file', label: 'open_service', keys: ['Ctrl+O', ''], fields: true },
  { id: 'save_service', cat: 'file', label: 'save_service', keys: ['Ctrl+S', ''], fields: true },
  { id: 'print_service', cat: 'file', label: 'print_service', keys: ['Ctrl+P', ''], fields: true },
  { id: 'quick_search', cat: 'tools', label: 'sc_quick_search', keys: ['Ctrl+K', ''], fields: true, modals: true },
  { id: 'alerts', cat: 'tools', label: 'alerts', keys: ['F7', ''], fields: true, modals: true },
  { id: 'configure', cat: 'settings', label: 'sc_configure', keys: ['Ctrl+,', ''], fields: true, modals: true },
  { id: 'go_live', cat: 'preview', label: 'sc_go_live', keys: ['Enter', ''] },
  { id: 'next_slide', cat: 'live', label: 'next_slide', keys: ['ArrowDown', 'PageDown'] },
  { id: 'next_slide_more', cat: 'live', label: 'sc_next_slide_more', keys: ['ArrowRight', 'Space'] },
  { id: 'prev_slide', cat: 'live', label: 'prev_slide', keys: ['ArrowUp', 'PageUp'] },
  { id: 'prev_slide_more', cat: 'live', label: 'sc_prev_slide_more', keys: ['ArrowLeft', ''] },
  { id: 'next_item', cat: 'live', label: 'sc_next_item', keys: ['Shift+ArrowDown', 'Shift+PageDown'] },
  { id: 'next_item_more', cat: 'live', label: 'sc_next_item_more', keys: ['Shift+ArrowRight', ''] },
  { id: 'prev_item', cat: 'live', label: 'sc_prev_item', keys: ['Shift+ArrowUp', 'Shift+PageUp'] },
  { id: 'prev_item_more', cat: 'live', label: 'sc_prev_item_more', keys: ['Shift+ArrowLeft', ''] },
  { id: 'blank', cat: 'live', label: 'sc_blank', keys: ['.', 'X'] },
  { id: 'theme', cat: 'live', label: 'sc_theme', keys: ['L', ''] },
  { id: 'desktop', cat: 'live', label: 'sc_desktop', keys: ['D', ''] },
  { id: 'undo_live', cat: 'live', label: 'live_undo', keys: ['Ctrl+Z', ''] },
  { id: 'return_live', cat: 'live', label: 'sc_return_live', keys: ['R', ''] },
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => ({
    id: `tag_v${n}`,
    cat: 'tags',
    label: 'sc_tag_verse',
    labelArg: String(n),
    keys: [String(n), ''],
    tag: `V${n}`
  })),
  { id: 'tag_c', cat: 'tags', label: 'sc_tag_chorus', keys: ['C', ''], tag: 'C' },
  { id: 'tag_b', cat: 'tags', label: 'sc_tag_bridge', keys: ['B', ''], tag: 'B' },
  { id: 'tag_p', cat: 'tags', label: 'sc_tag_pre_chorus', keys: ['P', ''], tag: 'P' },
  { id: 'tag_i', cat: 'tags', label: 'sc_tag_intro', keys: ['I', ''], tag: 'I' },
  { id: 'tag_e', cat: 'tags', label: 'sc_tag_ending', keys: ['E', ''], tag: 'E' },
  { id: 'delete_item', cat: 'service', label: 'sc_delete_item', keys: ['Delete', ''] },
  // Not Ctrl+Z: that is Live's. These change only the service list.
  { id: 'service_undo', cat: 'service', label: 'service_undo', keys: ['Ctrl+U', ''], fields: true },
  { id: 'service_redo', cat: 'service', label: 'service_redo', keys: ['Ctrl+Shift+U', ''], fields: true }
];

const ACTIONS_BY_ID = new Map(SHORTCUT_ACTIONS.map((a) => [a.id, a]));

export function actionById(id) {
  return ACTIONS_BY_ID.get(id) || null;
}

/** Keys the browser never hands to a page, so binding them would silently do nothing. */
const BROWSER_RESERVED = new Set(['Ctrl+W', 'Ctrl+T', 'Ctrl+N', 'Ctrl+Shift+W', 'Ctrl+Shift+T', 'Ctrl+Shift+N', 'Ctrl+Tab', 'Ctrl+Shift+Tab']);

export function isBrowserReserved(combo) {
  return BROWSER_RESERVED.has(combo);
}

const MODIFIER_KEYS = new Set(['Shift', 'Control', 'Alt', 'Meta', 'AltGraph', 'CapsLock', 'OS', 'Hyper', 'Super', 'Fn', 'FnLock', 'NumLock', 'ScrollLock']);

// What the punctuation keys type on a US layout, for layouts that put letters there.
const CODE_PUNCT = {
  Period: '.',
  Comma: ',',
  Slash: '/',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Minus: '-',
  Equal: '=',
  Backquote: '`',
  NumpadDecimal: '.',
  NumpadAdd: '+',
  NumpadSubtract: '-',
  NumpadMultiply: '*',
  NumpadDivide: '/'
};

/**
 * The key part of a shortcut for a keydown event (without modifiers), or null for a bare
 * modifier. Second value: whether Shift is part of the key itself (a shifted character such as
 * "?" already says Shift, so it isn't added again).
 */
function keyPart(e) {
  const k = e.key ?? '';
  const code = e.code ?? '';
  if (MODIFIER_KEYS.has(k)) return [null, false];
  if (k === ' ' || code === 'Space') return ['Space', false];
  // A Latin letter on the key: that letter (so AZERTY/Dvorak users get what the key says).
  if (/^[a-zA-Z]$/.test(k)) return [k.toUpperCase(), false];
  // Any other letter (Cyrillic etc.): the Latin letter at that position (event.code).
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter && k.length === 1 && /\p{L}/u.test(k)) return [letter[1], false];
  if (/^[0-9]$/.test(k)) return [k, false];
  // The digit row with Shift or on a layout that types symbols there (AZERTY): the digit.
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return [digit[1], false];
  if (letter && (k === 'Dead' || k === 'Unidentified' || k === 'Process' || k === '')) return [letter[1], false];
  if (k.length > 1 && k !== 'Dead' && k !== 'Unidentified' && k !== 'Process') return [k, false];
  if (k.length === 1) {
    // ASCII punctuation as typed: Shift is already in the character.
    if (k.charCodeAt(0) < 128) return [k, true];
    // A letter of another script on a punctuation key: what that key types on a US layout.
    if (CODE_PUNCT[code]) return [CODE_PUNCT[code], false];
    return [k.toUpperCase(), true];
  }
  if (CODE_PUNCT[code]) return [CODE_PUNCT[code], false];
  return [null, false];
}

/** The shortcut string for a keydown event ("Ctrl+Shift+ArrowRight"), or null for a bare modifier. */
export function comboFromEvent(e) {
  const [key, shiftInKey] = keyPart(e);
  if (!key) return null;
  let s = '';
  if (e.ctrlKey || e.metaKey) s += 'Ctrl+';
  if (e.altKey) s += 'Alt+';
  if (e.shiftKey && !shiftInKey) s += 'Shift+';
  return s + key;
}

/** Split "Ctrl+Shift+X" into { ctrl, alt, shift, key }. "Ctrl++" has the key "+". */
export function parseCombo(combo) {
  let rest = combo || '';
  const out = { ctrl: false, alt: false, shift: false, key: '' };
  for (;;) {
    if (rest.startsWith('Ctrl+') && rest.length > 5) { out.ctrl = true; rest = rest.slice(5); }
    else if (rest.startsWith('Alt+') && rest.length > 4) { out.alt = true; rest = rest.slice(4); }
    else if (rest.startsWith('Shift+') && rest.length > 6) { out.shift = true; rest = rest.slice(6); }
    else break;
  }
  out.key = rest;
  return out;
}

/** A named key such as Space, Enter, Delete, ArrowRight or F5 (not a character). */
export function isNamedKey(key) {
  return key.length > 1;
}

function isFunctionKey(key) {
  return /^F([1-9]|1[0-9]|2[0-4])$/.test(key);
}

/** What a text field does itself: undo, redo, copy, cut, paste, select all. */
const FIELD_KEYS = /^Ctrl\+(Shift\+)?[ZYCXVA]$/;

/** Shortcuts that are safe to fire while typing in a text field: Ctrl/Alt combinations or F-keys. */
export function worksWhileTyping(combo) {
  if (FIELD_KEYS.test(combo)) return false;
  const p = parseCombo(combo);
  return p.ctrl || p.alt || isFunctionKey(p.key);
}

const KEY_LABELS = {
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  Delete: 'Del',
  Escape: 'Esc',
  Backspace: 'Backspace',
  Insert: 'Ins'
};

const IS_MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || '');

/** How a shortcut is shown to the operator: "Ctrl+Shift+→", "PgDn", "Space". */
export function formatCombo(combo, mac = IS_MAC) {
  if (!combo) return '';
  const p = parseCombo(combo);
  const parts = [];
  if (p.ctrl) parts.push(mac ? '⌘' : 'Ctrl');
  if (p.alt) parts.push(mac ? '⌥' : 'Alt');
  if (p.shift) parts.push(mac ? '⇧' : 'Shift');
  parts.push(KEY_LABELS[p.key] || p.key);
  return parts.join(mac ? '' : '+');
}

/** Normalise one saved key: a string, or "" for none. */
function cleanKey(k) {
  return typeof k === 'string' ? k.trim() : '';
}

/**
 * The keys of every action, the saved ones over the defaults: { id: [primary, alternate] }.
 * Saved entries for actions that no longer exist are ignored.
 */
export function effectiveBindings(saved) {
  const out = {};
  for (const a of SHORTCUT_ACTIONS) {
    const s = saved && Array.isArray(saved[a.id]) ? saved[a.id] : null;
    out[a.id] = s ? [cleanKey(s[0]), cleanKey(s[1])] : [...a.keys];
  }
  return out;
}

/** Only the actions whose keys differ from the default, for saving. */
export function customisedBindings(bindings) {
  const out = {};
  for (const a of SHORTCUT_ACTIONS) {
    const b = bindings[a.id];
    if (!b) continue;
    if (b[0] !== a.keys[0] || b[1] !== a.keys[1]) out[a.id] = [b[0] || '', b[1] || ''];
  }
  return out;
}

/** Map from key string to action, for dispatching. The first action listed wins a clash. */
export function buildKeymap(bindings) {
  const map = new Map();
  for (const a of SHORTCUT_ACTIONS) {
    for (const k of bindings[a.id] || []) {
      if (k && !map.has(k)) map.set(k, a);
    }
  }
  return map;
}

/**
 * The action a keydown event asks for, or null. Exact match first. With Shift held on a named
 * key (Space, Enter, Delete, arrows…) that has nothing bound to its Shift form, Shift is ignored,
 * so Shift+Space still means Space as it always did.
 */
export function actionForEvent(keymap, e) {
  const combo = comboFromEvent(e);
  if (!combo) return null;
  const hit = keymap.get(combo);
  if (hit) return { action: hit, combo };
  const p = parseCombo(combo);
  if (p.shift && isNamedKey(p.key)) {
    const loose = combo.replace('Shift+', '');
    const a = keymap.get(loose);
    if (a) return { action: a, combo: loose };
  }
  return null;
}

/**
 * Which other action (and slot) already uses `combo`, ignoring the slot being changed.
 * Returns { action, slot } or null.
 */
export function findClash(bindings, combo, actionId, slot) {
  if (!combo) return null;
  for (const a of SHORTCUT_ACTIONS) {
    const keys = bindings[a.id] || [];
    for (let i = 0; i < keys.length; i++) {
      if (keys[i] !== combo) continue;
      if (a.id === actionId && i === slot) continue;
      return { action: a, slot: i };
    }
  }
  return null;
}
