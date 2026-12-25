import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SERVICE_STRINGS } from './i18n_service.js';
import { tr } from './i18n.js';
import { stepTip } from './serviceSteps.js';

const en = (k) => tr('en', k);
const bg = (k) => tr('bg', k);

test('the tooltip says what will be undone', () => {
  assert.equal(stepTip(en, { what: 'remove', title: 'Title' }), 'Undo: remove “Title”');
  assert.equal(stepTip(bg, { what: 'remove', title: 'Песен' }, true), 'Повтори: премахване на „Песен“');
  assert.equal(stepTip(en, { what: 'new' }), 'Undo: new service');
  assert.equal(stepTip(en, null), 'Nothing to undo in the service');
  assert.equal(stepTip(en, undefined, true), 'Nothing to redo in the service');
  assert.equal(stepTip(en, { what: 'add', title: '$& {what}' }), 'Undo: add “$& {what}”');
});

test('every kind of step the server sends has a text', () => {
  const rust = readFileSync(new URL('../../../src/service_history.rs', import.meta.url), 'utf8');
  const kinds = [.../pub enum StepKind \{([^}]*)\}/.exec(rust)[1].matchAll(/^\s*([A-Z]\w*),/gm)].map((m) => m[1].replace(/(?!^)([A-Z])/g, '_$1').toLowerCase());
  assert.ok(kinds.length >= 9);
  for (const k of kinds) for (const lang of ['en', 'bg']) assert.notEqual(tr(lang, `step_${k}`), `step_${k}`);
});

test('every text is there in both languages', () => {
  assert.deepEqual(Object.keys(SERVICE_STRINGS.bg), Object.keys(SERVICE_STRINGS.en));
  for (const [k, v] of Object.entries(SERVICE_STRINGS.bg)) {
    assert.match(v, /[Ѐ-ӿ]/, k);
    assert.deepEqual(v.match(/\{\w+\}/g), SERVICE_STRINGS.en[k].match(/\{\w+\}/g), k);
    assert.equal(tr('bg', k), v);
  }
});
