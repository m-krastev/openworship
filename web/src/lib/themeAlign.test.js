import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hAlignCss, vAlignCss, footerAlignCss } from './themeAlign.js';

test("OpenLP's horizontal codes: 0 left, 1 right, 2 centre, 3 justify", () => {
  assert.deepEqual([0, 1, 2, 3].map((c) => hAlignCss(c)), ['left', 'right', 'center', 'justify']);
  assert.equal(hAlignCss(9), 'center');
  assert.equal(hAlignCss(undefined, 'left'), 'left');
});

test("OpenLP's vertical codes: 0 top, 1 middle, 2 bottom", () => {
  assert.deepEqual([0, 1, 2].map((c) => vAlignCss(c)), ['flex-start', 'center', 'flex-end']);
  assert.equal(vAlignCss(null, 'flex-start'), 'flex-start');
});

test('a theme without footer alignment (OpenLP 3.0 and older) gets left / top', () => {
  assert.deepEqual(footerAlignCss({ font_main_size: 48 }), ['text-align: left', 'justify-content: flex-start']);
  assert.deepEqual(footerAlignCss(null), ['text-align: left', 'justify-content: flex-start']);
});

test('the footer follows the theme, with OpenLP padding when bottom-aligned', () => {
  const css = footerAlignCss({ horizontal_align_footer: 2, vertical_align_footer: 2, font_main_size: 48 });
  assert.deepEqual(css, ['text-align: center', 'justify-content: flex-end', 'padding-bottom: 6px']);
  assert.deepEqual(footerAlignCss({ horizontal_align_footer: 1, vertical_align_footer: 1 }), [
    'text-align: right',
    'justify-content: center'
  ]);
});
