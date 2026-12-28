import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EXPORT_USAGE_STRINGS } from './i18n_export_usage.js';
import { tr } from './i18n.js';

test('every export/usage string has both English and Bulgarian Cyrillic text', () => {
  const en = Object.keys(EXPORT_USAGE_STRINGS.en).sort();
  const bg = Object.keys(EXPORT_USAGE_STRINGS.bg).sort();
  assert.deepEqual(bg, en);
  const PROPER_NOUN_KEYS = new Set(['export_fmt_openlyrics', 'export_fmt_chordpro', 'export_openlyrics', 'export_chordpro', 'usage_col_ccli']);
  for (const k of en) {
    assert.ok(EXPORT_USAGE_STRINGS.en[k].trim(), k);
    assert.ok(EXPORT_USAGE_STRINGS.bg[k].trim(), k);
    if (!PROPER_NOUN_KEYS.has(k)) {
      assert.match(EXPORT_USAGE_STRINGS.bg[k], /[Ѐ-ӿ]/, k);
    }
  }
});

test('export/usage strings are registered in the main i18n dictionaries', () => {
  for (const k of Object.keys(EXPORT_USAGE_STRINGS.en)) {
    assert.equal(tr('en', k), EXPORT_USAGE_STRINGS.en[k]);
    assert.equal(tr('bg', k), EXPORT_USAGE_STRINGS.bg[k]);
  }
});
