import { test } from 'node:test';
import assert from 'node:assert/strict';
import { OUTPUTS_STRINGS } from './i18n_outputs.js';
import { tr } from './i18n.js';

test('every outputs string has an English and a Bulgarian text', () => {
  const en = Object.keys(OUTPUTS_STRINGS.en).sort();
  const bg = Object.keys(OUTPUTS_STRINGS.bg).sort();
  assert.deepEqual(bg, en);
  for (const k of en) {
    assert.ok(OUTPUTS_STRINGS.en[k].trim(), k);
    assert.ok(OUTPUTS_STRINGS.bg[k].trim(), k);
    // Bulgarian texts are written in Cyrillic, not left in English.
    assert.match(OUTPUTS_STRINGS.bg[k], /[Ѐ-ӿ]/, k);
  }
});

test('the outputs strings are registered in the main dictionaries', () => {
  for (const k of Object.keys(OUTPUTS_STRINGS.en)) {
    assert.equal(tr('en', k), OUTPUTS_STRINGS.en[k]);
    assert.equal(tr('bg', k), OUTPUTS_STRINGS.bg[k]);
  }
});
