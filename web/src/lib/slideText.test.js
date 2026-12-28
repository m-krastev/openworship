import { test } from 'node:test';
import assert from 'node:assert/strict';
import { footerShown, mainBoxStyle, textShadow } from './slideText.js';

const theme = {
  font_main_x: 10, font_main_y: 20, font_main_width: 1900, font_main_height: 800, font_main_size: 48, font_main_name: 'Deja "Vu";}',
  font_main_color: '#ff0000', font_main_bold: false, font_main_outline: true, font_main_outline_size: 2, font_main_outline_color: '#000000',
  horizontal_align: 1, vertical_align: 2
};

test('a card has the box, the font and the size of the projector: only its outline is simpler', () => {
  const without = (style) => style.replace(/; text-shadow:.*/, '');
  assert.equal(without(mainBoxStyle(theme)), without(mainBoxStyle(theme, { light: true })));
  const style = mainBoxStyle(theme);
  for (const part of ['left: 10px', 'width: 1900px', 'font-size: 48pt', 'text-align: right', 'justify-content: flex-end', 'font-weight: 400']) assert.ok(style.includes(part), part);
  assert.ok(style.includes('font-family: "Deja Vu}", Arial'), 'a name can’t end the style');
});

test('the outline: every step, or its rim', () => {
  const o = { outline: true, outlineSize: 2, outlineColor: '#000000' };
  assert.equal(textShadow(o).split('pt 0pt').length - 1, 24);
  assert.equal(textShadow(o, true).split('pt 0pt').length - 1, 8);
  assert.equal(textShadow({ ...o, outline: false }), '');
  assert.equal(textShadow({ shadow: true, shadowSize: 3, shadowColor: '#000000' }, true).split('pt 0pt').length - 1, 1);
});

test('no footer without words, or where the theme hides it', () => {
  const t = { font_footer_size: 12, font_footer_y: 1000, font_footer_height: 60, font_footer_width: 1900 };
  assert.deepEqual([footerShown(t, ''), footerShown(t, 'x'), footerShown(null, 'x')], [false, true, true]);
  assert.equal(footerShown({ ...t, font_footer_size: 0 }, 'x'), false);
  assert.equal(footerShown({ ...t, font_footer_y: 1080 }, 'x'), false);
});
