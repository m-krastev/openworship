import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SERVICE_STRINGS } from './i18n_service.js';
import { tr } from './i18n.js';

test('every text is there in both languages', () => {
  assert.deepEqual(Object.keys(SERVICE_STRINGS.bg), Object.keys(SERVICE_STRINGS.en));
  for (const [k, v] of Object.entries(SERVICE_STRINGS.bg)) {
    assert.match(v, /[Ѐ-ӿ]/, k);
    assert.deepEqual(v.match(/\{\w+\}/g), SERVICE_STRINGS.en[k].match(/\{\w+\}/g), k);
    assert.equal(tr('bg', k), v);
  }
});
