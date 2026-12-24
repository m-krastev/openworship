// Run with: (cd web && npm test)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  MACRO_ACTION_TYPES,
  MACRO_COLORS,
  MASK_MODES,
  defaultAction,
  macroName,
  moveStep,
  normalizeMacroDraft,
  recentServiceDir,
  recentServiceLabel
} from './macros.js';
import { CONSOLE_TOOLS_STRINGS } from './i18n_console_tools.js';

test('defaultAction produces valid payloads for every editable step type', () => {
  for (const type of MACRO_ACTION_TYPES) {
    const act = defaultAction(type);
    assert.equal(act.type, type);
  }
  assert.deepEqual(defaultAction('set_mask'), { type: 'set_mask', mode: 'normal' });
  assert.deepEqual(defaultAction('set_logo'), { type: 'set_logo', visible: true });
  assert.deepEqual(defaultAction('mpv_fade_out'), { type: 'mpv_fade_out', duration_ms: 1500 });
  assert.deepEqual(defaultAction('mpv_fade_in'), { type: 'mpv_fade_in', duration_ms: 1500, target_volume: 100 });
  assert.deepEqual(defaultAction('mpv_stop'), { type: 'mpv_stop' });
});

test('moveStep reorders steps immutably and ignores out-of-bounds moves', () => {
  const orig = [{ type: 'clear_text' }, { type: 'clear_props' }, { type: 'mpv_stop' }];
  const down = moveStep(orig, 0, 1);
  assert.deepEqual(
    down.map((a) => a.type),
    ['clear_props', 'clear_text', 'mpv_stop']
  );
  // Original array not mutated
  assert.equal(orig[0].type, 'clear_text');
  // Out of bounds returns same order
  assert.deepEqual(moveStep(orig, 0, -1), orig);
  assert.deepEqual(moveStep(orig, 2, 1), orig);
});

test('normalizeMacroDraft trims name, validates color, and clamps numbers', () => {
  const out = normalizeMacroDraft({
    name: '  Evening Prayer  ',
    color: 'not-a-hex',
    actions: [
      { type: 'set_mask', mode: 'invalid' },
      { type: 'mpv_fade_out', duration_ms: -50 },
      { type: 'mpv_fade_in', duration_ms: 999999, target_volume: 150 },
      { type: 'set_logo', visible: 0 }
    ]
  });
  assert.equal(out.name, 'Evening Prayer');
  assert.equal(out.color, MACRO_COLORS[0]);
  assert.deepEqual(out.actions, [
    { type: 'set_mask', mode: MASK_MODES[0] },
    { type: 'mpv_fade_out', duration_ms: 0 },
    { type: 'mpv_fade_in', duration_ms: 60000, target_volume: 100 },
    { type: 'set_logo', visible: false }
  ]);
});

test('recentServiceLabel and recentServiceDir format POSIX and Windows paths', () => {
  assert.equal(recentServiceLabel({ name: 'Sunday 2026-12-24.osz', path: '/Users/church/Services/Sunday 2026-12-24.osz' }), 'Sunday 2026-12-24');
  assert.equal(recentServiceLabel({ path: 'C:\\Church\\Services\\Easter.oszl' }), 'Easter');
  assert.equal(recentServiceLabel({}), '');
  assert.equal(recentServiceDir('/Users/church/Services/Sunday.osz'), 'Services');
  assert.equal(recentServiceDir('C:\\Church\\Services\\Easter.osz'), 'Services');
  assert.equal(recentServiceDir('Sunday.osz'), '');
});

test('console tools i18n strings exist in both English and Bulgarian with matching placeholders', () => {
  const en = Object.keys(CONSOLE_TOOLS_STRINGS.en).sort();
  const bg = Object.keys(CONSOLE_TOOLS_STRINGS.bg).sort();
  assert.deepEqual(bg, en);
  const placeholders = (s) => (s.match(/\{\w+\}/g) || []).sort().join();
  for (const k of en) {
    assert.ok(CONSOLE_TOOLS_STRINGS.en[k].trim(), k);
    assert.ok(CONSOLE_TOOLS_STRINGS.bg[k].trim(), k);
    assert.equal(placeholders(CONSOLE_TOOLS_STRINGS.bg[k]), placeholders(CONSOLE_TOOLS_STRINGS.en[k]), k);
  }
});

test('a built-in macro is translated until it is renamed', () => {
  assert.equal(macroName({ id: 'start-worship', name: 'Start Worship' }, 'bg'), 'Начало на хваленето');
  assert.equal(macroName({ id: 'start-worship', name: 'Хваление' }, 'bg'), 'Хваление');
  assert.equal(macroName({ id: 'm-1', name: 'Mine' }, 'bg'), 'Mine');
});
