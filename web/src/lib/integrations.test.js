import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  ACTIONS,
  parseMidiLines,
  formatMidiLines,
  parseOscLines,
  formatOscLines,
  parseAddressList,
  applyLowPower
} from './integrations.js';
import { INTEGRATION_STRINGS } from './i18n_integrations.js';
import { tr } from './i18n.js';

test('MIDI lines become the server mappings and back', () => {
  const text = [
    'note 36 next-slide',
    '  # a comment',
    '',
    'note 37 ch10 prev-slide',
    'CC 64 toggle-blank',
    'program 4 item 5',
    'note 40 section C',
    'note 41 alert Parking: car 1234'
  ].join('\n');
  const { mappings, errors } = parseMidiLines(text);
  assert.deepEqual(errors, []);
  assert.deepEqual(mappings, [
    { kind: 'note', channel: null, number: 36, action: 'next-slide' },
    { kind: 'note', channel: 10, number: 37, action: 'prev-slide' },
    { kind: 'cc', channel: null, number: 64, action: 'toggle-blank' },
    { kind: 'program', channel: null, number: 4, action: 'item', n: 5 },
    { kind: 'note', channel: null, number: 40, action: 'section', tag: 'C' },
    { kind: 'note', channel: null, number: 41, action: 'alert', text: 'Parking: car 1234' }
  ]);
  assert.equal(
    formatMidiLines(mappings),
    'note 36 next-slide\nnote 37 ch10 prev-slide\ncc 64 toggle-blank\nprogram 4 item 5\nnote 40 section C\nnote 41 alert Parking: car 1234'
  );
  assert.deepEqual(parseMidiLines(formatMidiLines(mappings)).mappings, mappings);
});

test('MIDI lines that are wrong say which line and why', () => {
  const { mappings, errors } = parseMidiLines('note 128 next-slide\nnote 1 explode\nnote 2 item\nnote 3 ch17 blank\nbanana\nnote 4 item 0');
  assert.equal(mappings.length, 0);
  assert.deepEqual(errors, [
    { line: 1, error: 'bad' },
    { line: 2, error: 'unknown', name: 'explode' },
    { line: 3, error: 'arg', name: 'item' },
    { line: 4, error: 'bad' },
    { line: 5, error: 'bad' },
    { line: 6, error: 'arg', name: 'item' }
  ]);
});

test('OSC lines', () => {
  const { mappings, errors } = parseOscLines('/1/push1 next-slide\n/1/push2 item 3\n/x\nnot-an-address blank');
  assert.deepEqual(mappings, [
    { address: '/1/push1', action: 'next-slide' },
    { address: '/1/push2', action: 'item', n: 3 }
  ]);
  assert.deepEqual(errors, [{ line: 3, error: 'bad' }, { line: 4, error: 'bad' }]);
  assert.equal(formatOscLines(mappings), '/1/push1 next-slide\n/1/push2 item 3');
});

test('address lists', () => {
  assert.deepEqual(parseAddressList(' 192.168.1.5, 192.168.1.6;10.0.0.1 '), ['192.168.1.5', '192.168.1.6', '10.0.0.1']);
  assert.deepEqual(parseAddressList(''), []);
});

test('every action is one the server knows', () => {
  assert.equal(new Set(ACTIONS).size, ACTIONS.length);
  assert.ok(ACTIONS.includes('next-slide') && ACTIONS.includes('toggle-blank'));
});

test('low-power mode sets one class on the page', () => {
  const classes = new Set();
  const root = { classList: { toggle: (c, on) => (on ? classes.add(c) : classes.delete(c)) } };
  applyLowPower({ low_power: true }, root);
  assert.ok(classes.has('ow-low-power'));
  applyLowPower({ low_power: false }, root);
  assert.ok(!classes.has('ow-low-power'));
  applyLowPower(null, root);
  assert.ok(!classes.has('ow-low-power'));
});

test('every integrations string has an English and a Bulgarian text', () => {
  const en = Object.keys(INTEGRATION_STRINGS.en).sort();
  assert.deepEqual(Object.keys(INTEGRATION_STRINGS.bg).sort(), en);
  for (const k of en) {
    assert.ok(INTEGRATION_STRINGS.en[k].trim(), k);
    assert.match(INTEGRATION_STRINGS.bg[k], /[Ѐ-ӿ]/, k);
    assert.equal(tr('en', k), INTEGRATION_STRINGS.en[k]);
    assert.equal(tr('bg', k), INTEGRATION_STRINGS.bg[k]);
  }
});
