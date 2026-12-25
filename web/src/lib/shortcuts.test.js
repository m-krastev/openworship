// Run with: (cd web && npm test)   — plain node:test, no extra dependencies.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  SHORTCUT_ACTIONS,
  actionForEvent,
  buildKeymap,
  comboFromEvent,
  customisedBindings,
  effectiveBindings,
  findClash,
  formatCombo,
  parseCombo,
  worksWhileTyping
} from './shortcuts.js';

const ev = (key, code, mods = {}) => ({ key, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
const keymap = buildKeymap(effectiveBindings({}));
const actionOf = (e) => actionForEvent(keymap, e)?.action.id ?? null;

test('every key the console had before still does the same thing', () => {
  const cases = [
    [ev('ArrowRight', 'ArrowRight'), 'next_slide_more'],
    [ev('PageDown', 'PageDown'), 'next_slide'],
    [ev('ArrowDown', 'ArrowDown'), 'next_slide'],
    [ev(' ', 'Space'), 'next_slide_more'],
    [ev(' ', 'Space', { shiftKey: true }), 'next_slide_more'],
    [ev('ArrowLeft', 'ArrowLeft'), 'prev_slide_more'],
    [ev('PageUp', 'PageUp'), 'prev_slide'],
    [ev('ArrowUp', 'ArrowUp'), 'prev_slide'],
    [ev('ArrowRight', 'ArrowRight', { shiftKey: true }), 'next_item_more'],
    [ev('PageDown', 'PageDown', { shiftKey: true }), 'next_item'],
    [ev('ArrowDown', 'ArrowDown', { shiftKey: true }), 'next_item'],
    [ev('ArrowLeft', 'ArrowLeft', { shiftKey: true }), 'prev_item_more'],
    [ev('PageUp', 'PageUp', { shiftKey: true }), 'prev_item'],
    [ev('ArrowUp', 'ArrowUp', { shiftKey: true }), 'prev_item'],
    [ev('Enter', 'Enter'), 'go_live'],
    [ev('Enter', 'NumpadEnter'), 'go_live'],
    [ev('Enter', 'Enter', { shiftKey: true }), 'go_live'],
    [ev('Delete', 'Delete'), 'delete_item'],
    [ev('.', 'Period'), 'blank'],
    [ev('x', 'KeyX'), 'blank'],
    [ev('X', 'KeyX'), 'blank'], // Caps Lock
    [ev('l', 'KeyL'), 'theme'],
    [ev('d', 'KeyD'), 'desktop'],
    [ev('c', 'KeyC'), 'tag_c'],
    [ev('b', 'KeyB'), 'tag_b'],
    [ev('1', 'Digit1'), 'tag_v1'],
    [ev('9', 'Digit9'), 'tag_v9'],
    [ev('3', 'Numpad3'), 'tag_v3'],
    [ev('F7', 'F7'), 'alerts'],
    [ev('k', 'KeyK', { ctrlKey: true }), 'quick_search'],
    [ev('k', 'KeyK', { metaKey: true }), 'quick_search'],
    [ev('z', 'KeyZ', { metaKey: true }), 'undo_live'],
    [ev('s', 'KeyS', { ctrlKey: true }), 'save_service'],
    [ev('o', 'KeyO', { ctrlKey: true }), 'open_service'],
    [ev(',', 'Comma', { ctrlKey: true }), 'configure'],
    [ev('u', 'KeyU', { ctrlKey: true }), 'service_undo'],
    [ev('U', 'KeyU', { ctrlKey: true, shiftKey: true }), 'service_redo'],
    [ev('г', 'KeyU', { ctrlKey: true }), 'service_undo'],
    [ev('u', 'KeyU'), null]
  ];
  for (const [e, want] of cases) assert.equal(actionOf(e), want, `${e.key} ${JSON.stringify(e)}`);
});

test('keys that did nothing before still do nothing', () => {
  for (const e of [
    ev('!', 'Digit1', { shiftKey: true }), // Shift+digit
    ev('C', 'KeyC', { shiftKey: true }),
    ev('c', 'KeyC', { ctrlKey: true }), // copy
    ev('v', 'KeyV', { metaKey: true }), // paste
    ev('ArrowRight', 'ArrowRight', { altKey: true }), // browser back/forward
    ev('0', 'Digit0'),
    ev('Shift', 'ShiftLeft', { shiftKey: true }),
    ev('F5', 'F5')
  ]) {
    assert.equal(actionOf(e), null, JSON.stringify(e));
  }
});

test('a Bulgarian (Cyrillic) layout uses the key position for letters', () => {
  // BDS / phonetic layouts type Cyrillic letters on the Latin letter keys.
  assert.equal(actionOf(ev('ц', 'KeyC')), 'tag_c');
  assert.equal(actionOf(ev('б', 'KeyB')), 'tag_b');
  assert.equal(actionOf(ev('л', 'KeyL')), 'theme');
  assert.equal(actionOf(ev('д', 'KeyD')), 'desktop');
  assert.equal(actionOf(ev('ь', 'KeyX')), 'blank');
  assert.equal(actionOf(ev('к', 'KeyK', { ctrlKey: true })), 'quick_search');
  assert.equal(actionOf(ev('з', 'KeyZ', { ctrlKey: true })), 'undo_live');
  // A Cyrillic letter on the period key (BDS) still blanks: what the key types on a US layout.
  assert.equal(actionOf(ev('ю', 'Period')), 'blank');
  assert.equal(comboFromEvent(ev('Ш', 'KeyW', { shiftKey: true })), 'Shift+W');
});

test('a Latin layout uses the letter on the key, and the digit row gives digits', () => {
  // AZERTY: the key at the QWERTY "Q" position types "a".
  assert.equal(comboFromEvent(ev('a', 'KeyQ')), 'A');
  // AZERTY digit row types "&" without Shift: still the digit 1.
  assert.equal(comboFromEvent(ev('&', 'Digit1')), '1');
  assert.equal(comboFromEvent(ev('?', 'Slash', { shiftKey: true })), '?');
});

test('modifiers are written in a fixed order and Cmd counts as Ctrl', () => {
  assert.equal(comboFromEvent(ev('ArrowRight', 'ArrowRight', { shiftKey: true, altKey: true, metaKey: true })), 'Ctrl+Alt+Shift+ArrowRight');
  assert.deepEqual(parseCombo('Ctrl+Shift+ArrowRight'), { ctrl: true, alt: false, shift: true, key: 'ArrowRight' });
  assert.deepEqual(parseCombo('Ctrl++'), { ctrl: true, alt: false, shift: false, key: '+' });
  assert.equal(formatCombo('Ctrl+Shift+PageDown', false), 'Ctrl+Shift+PgDn');
  assert.equal(formatCombo('ArrowLeft', false), '←');
});

test('only Ctrl/Alt/F-key shortcuts may fire while typing', () => {
  assert.equal(worksWhileTyping('Ctrl+S'), true);
  assert.equal(worksWhileTyping('F7'), true);
  assert.equal(worksWhileTyping('S'), false);
  assert.equal(worksWhileTyping('Shift+S'), false);
  assert.equal(worksWhileTyping('Space'), false);
});

test('saved keys override defaults, and only changes are saved', () => {
  const saved = { blank: ['B', ''], unknown_action: ['Q', ''] };
  const b = effectiveBindings(saved);
  assert.deepEqual(b.blank, ['B', '']);
  assert.deepEqual(b.next_slide, ['ArrowDown', 'PageDown']);
  assert.equal(b.unknown_action, undefined);
  assert.deepEqual(customisedBindings(b), { blank: ['B', ''] });
  assert.deepEqual(customisedBindings(effectiveBindings({})), {});
});

test('a clash names the action that already has the key', () => {
  const b = effectiveBindings({});
  assert.equal(findClash(b, 'C', 'blank', 1)?.action.id, 'tag_c');
  assert.equal(findClash(b, 'X', 'blank', 1), null, 'its own slot is no clash');
  assert.equal(findClash(b, 'Q', 'blank', 1), null);
});

test('the default table has no clashes and at most two keys per action', () => {
  const seen = new Map();
  for (const a of SHORTCUT_ACTIONS) {
    assert.equal(a.keys.length, 2, a.id);
    for (const k of a.keys.filter(Boolean)) {
      assert.ok(!seen.has(k), `${k} is used by ${seen.get(k)} and ${a.id}`);
      seen.set(k, a.id);
    }
  }
});

// Real key events (key = what the layout types, code = the key's position) for the two Bulgarian
// layouts, from xkeyboard-config symbols/bg ("bds" and "phonetic").
test('Bulgarian BDS layout: punctuation is the character typed, the Period key stays Blank', () => {
  const ctrl = { ctrlKey: true };
  const cases = [
    [ev('.', 'Equal'), 'blank'], // "." is on the Equal key in BDS
    [ev('л', 'Period'), 'blank'], // the clicker's blank key types л in BDS
    [ev('б', 'Slash'), null], // "/" position: nothing bound
    [ev('Б', 'Slash', { shiftKey: true }), null],
    [ev(',', 'KeyQ'), null], // "," alone does nothing
    [ev(',', 'KeyQ', ctrl), 'configure'], // Ctrl + the BDS comma key = Ctrl+,
    [ev('р', 'Comma', ctrl), 'configure'], // and the key with the "," legend too
    [ev('ы', 'KeyQ', { shiftKey: true }), null],
    [ev('ъ', 'KeyC'), 'tag_c'], // letters by position
    [ev('з', 'KeyP', ctrl), 'print_service'],
    [ev('ю', 'KeyZ', ctrl), 'undo_live'],
    [ev('я', 'KeyS', ctrl), 'save_service'],
    [ev('(', 'Backquote'), null]
  ];
  for (const [e, want] of cases) assert.equal(actionOf(e), want, `${e.code} "${e.key}"${e.ctrlKey ? ' +Ctrl' : ''}`);
  assert.equal(comboFromEvent(ev(',', 'KeyQ', ctrl)), 'Ctrl+,');
  assert.equal(comboFromEvent(ev('б', 'Slash')), '/');
});

test('Bulgarian Phonetic layout: US punctuation, Cyrillic letters by position', () => {
  const ctrl = { ctrlKey: true };
  const cases = [
    [ev('.', 'Period'), 'blank'],
    [ev('/', 'Slash'), null],
    [ev(',', 'Comma', ctrl), 'configure'],
    [ev('я', 'KeyQ', ctrl), null], // Ctrl+Q: nothing bound
    [ev('ш', 'BracketLeft'), null],
    [ev('ц', 'KeyC'), 'tag_c'],
    [ev('б', 'KeyB'), 'tag_b'],
    [ev('ь', 'KeyX'), 'blank'],
    [ev('п', 'KeyP', ctrl), 'print_service'],
    [ev('к', 'KeyK', ctrl), 'quick_search']
  ];
  for (const [e, want] of cases) assert.equal(actionOf(e), want, `${e.code} "${e.key}"${e.ctrlKey ? ' +Ctrl' : ''}`);
});

test('Ctrl+Z and the other text editing keys stay with the text field, whatever they are given to', () => {
  for (const k of ['Ctrl+Z', 'Ctrl+Shift+Z', 'Ctrl+Y', 'Ctrl+C', 'Ctrl+X', 'Ctrl+V', 'Ctrl+A']) assert.equal(worksWhileTyping(k), false, k);
  for (const k of ['Ctrl+U', 'Ctrl+Shift+U', 'Ctrl+S', 'F7', 'Alt+Z']) assert.equal(worksWhileTyping(k), true, k);
  const keys = effectiveBindings({}).service_undo.concat(effectiveBindings({}).service_redo).filter(Boolean);
  for (const k of keys) assert.equal(findClash(effectiveBindings({}), k, k === 'Ctrl+U' ? 'service_undo' : 'service_redo', 0), null);
});

test('only dialog openers may run while their own dialog is open; Live undo never behind a dialog', () => {
  const withModals = SHORTCUT_ACTIONS.filter((a) => a.modals).map((a) => a.id).sort();
  assert.deepEqual(withModals, ['alerts', 'configure', 'quick_search']);
});
