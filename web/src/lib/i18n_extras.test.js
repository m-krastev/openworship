import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EXTRAS_STRINGS } from './i18n_extras.js';
import { tr } from './i18n.js';

test('every extras string has an English and a Bulgarian text', () => {
  const en = Object.keys(EXTRAS_STRINGS.en).sort();
  const bg = Object.keys(EXTRAS_STRINGS.bg).sort();
  assert.deepEqual(bg, en);
  for (const k of en) {
    assert.ok(EXTRAS_STRINGS.en[k].trim(), k);
    assert.ok(EXTRAS_STRINGS.bg[k].trim(), k);
    // Bulgarian texts are written in Cyrillic, not left in English.
    assert.match(EXTRAS_STRINGS.bg[k], /[Ѐ-ӿ]/, k);
  }
});

test('the extras are registered in the main dictionaries', () => {
  for (const k of Object.keys(EXTRAS_STRINGS.en)) {
    assert.equal(tr('en', k), EXTRAS_STRINGS.en[k]);
    assert.equal(tr('bg', k), EXTRAS_STRINGS.bg[k]);
  }
});
