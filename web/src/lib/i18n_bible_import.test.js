import test from 'node:test';
import assert from 'node:assert/strict';
import { BIBLE_IMPORT_STRINGS } from './i18n_bible_import.js';
import { tr } from './i18n.js';

test('every bible import string has an English and a Bulgarian text', () => {
  const enKeys = Object.keys(BIBLE_IMPORT_STRINGS.en).sort();
  const bgKeys = Object.keys(BIBLE_IMPORT_STRINGS.bg).sort();
  assert.deepEqual(bgKeys, enKeys);
  for (const k of enKeys) {
    assert.ok(BIBLE_IMPORT_STRINGS.en[k].trim().length > 0, `empty en.${k}`);
    assert.ok(BIBLE_IMPORT_STRINGS.bg[k].trim().length > 0, `empty bg.${k}`);
  }
});

test('the bible import strings are registered in the main dictionaries', () => {
  for (const k of Object.keys(BIBLE_IMPORT_STRINGS.en)) {
    assert.equal(tr('en', k), BIBLE_IMPORT_STRINGS.en[k]);
    assert.equal(tr('bg', k), BIBLE_IMPORT_STRINGS.bg[k]);
  }
});
