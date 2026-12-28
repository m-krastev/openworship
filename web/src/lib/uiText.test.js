import test from 'node:test';
import assert from 'node:assert/strict';
import { changeUiText, loadUiText, onlyHere, showUiText } from './uiText.js';

const store = (all = {}) => ({ getItem: (k) => all[k] ?? null, setItem: (k, v) => (all[k] = v) });
const style = () => {
  const all = {};
  return { all, setProperty: (k, v) => (all[k] = v), removeProperty: (k) => delete all[k] };
};
const normal = { size: 14, font: '' };

test('what was chosen is remembered; what makes no sense counts as not chosen', () => {
  assert.deepEqual(loadUiText(store()), normal);
  assert.deepEqual(loadUiText(store({ ow_ui_text_size: 'large' })), normal);
  assert.deepEqual(loadUiText({ getItem: () => { throw new Error(); } }), normal);
  assert.deepEqual([3, 11.6, 99, ''].map((size) => loadUiText(store({ ow_ui_text_size: size })).size), [10, 12, 24, 14]);
  const s = store();
  globalThis.document = { documentElement: { style: style() } };
  assert.deepEqual(changeUiText({ size: '17' }, s), { size: 17, font: '' });
  assert.deepEqual(changeUiText({ font: 'Bookman "Old"; Style' }, s), { size: 17, font: 'Bookman Old Style' });
  assert.deepEqual(loadUiText(s), { size: 17, font: 'Bookman Old Style' });
  delete globalThis.document;
});

test('shown, and taken back', () => {
  const s = style();
  showUiText({ size: 21, font: 'Tahoma' }, s);
  assert.deepEqual(s.all, { '--ui-scale': 1.5, '--font-ui': '"Tahoma", system-ui, sans-serif' });
  showUiText(normal, s);
  assert.deepEqual(s.all, {});
});

test('on another computer only the fonts that it has', () => {
  const widths = { monospace: 10, serif: 12, '"Arial", monospace': 11, '"Arial", serif': 11, '"Mono", monospace': 10, '"Mono", serif': 10 };
  const ctx = { measureText: () => ({ width: widths[ctx.font.slice(5)] ?? widths[ctx.font.split(', ').at(-1)] }) };
  assert.deepEqual(onlyHere(['Arial', 'Mono', 'Nowhere'], ctx), ['Arial', 'Mono']);
});
