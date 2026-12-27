import { test } from 'node:test';
import assert from 'node:assert/strict';
import { GRID_SIZES, SLIDE_VIEWS, baseName, cardBackground, cardTextColor, cssColor, gridMove, loadSlidePref, saveSlidePref } from './slideGrid.js';

function memoryStorage() {
  const m = new Map();
  return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), m };
}

test('List is the default and each panel remembers its own view and size', () => {
  const s = memoryStorage();
  assert.equal(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list', s), 'list');
  saveSlidePref('preview', 'view', 'grid', s);
  saveSlidePref('live', 'size', 'l', s);
  assert.equal(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list', s), 'grid');
  assert.equal(loadSlidePref('live', 'view', SLIDE_VIEWS, 'list', s), 'list');
  assert.equal(loadSlidePref('live', 'size', GRID_SIZES, 'm', s), 'l');
  assert.equal(loadSlidePref('preview', 'size', GRID_SIZES, 'm', s), 'm');
});

test('an unknown stored value or a broken storage falls back to the default', () => {
  const s = memoryStorage();
  s.setItem('ow_slides_view_preview', 'mosaic');
  assert.equal(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list', s), 'list');
  const broken = { getItem() { throw new Error('denied'); }, setItem() { throw new Error('denied'); } };
  assert.equal(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list', broken), 'list');
  assert.doesNotThrow(() => saveSlidePref('preview', 'view', 'grid', broken));
  assert.equal(loadSlidePref('preview', 'view', SLIDE_VIEWS, 'list', undefined), 'list');
});

test('arrow keys move through a grid by card and by row', () => {
  // 10 cards, 4 per row:  0 1 2 3 / 4 5 6 7 / 8 9
  assert.equal(gridMove(5, 'ArrowRight', 4, 10), 6);
  assert.equal(gridMove(5, 'ArrowLeft', 4, 10), 4);
  assert.equal(gridMove(3, 'ArrowRight', 4, 10), 4, 'Right at the end of a row wraps to the next row');
  assert.equal(gridMove(5, 'ArrowUp', 4, 10), 1);
  assert.equal(gridMove(1, 'ArrowDown', 4, 10), 5);
  assert.equal(gridMove(6, 'ArrowDown', 4, 10), 9, 'Down into a short last row lands on its last card');
  assert.equal(gridMove(0, 'Home', 4, 10), null);
  assert.equal(gridMove(6, 'Home', 4, 10), 0);
  assert.equal(gridMove(6, 'End', 4, 10), 9);
});

test('keys that would leave the grid, or are not navigation keys, do nothing', () => {
  assert.equal(gridMove(0, 'ArrowLeft', 4, 10), null);
  assert.equal(gridMove(9, 'ArrowRight', 4, 10), null);
  assert.equal(gridMove(2, 'ArrowUp', 4, 10), null);
  assert.equal(gridMove(9, 'ArrowDown', 4, 10), null);
  assert.equal(gridMove(8, 'ArrowDown', 4, 10), null);
  assert.equal(gridMove(3, 'Enter', 4, 10), null);
  assert.equal(gridMove(0, 'ArrowRight', 4, 0), null);
  assert.equal(gridMove(0, 'ArrowDown', 0, 3), 1, 'a zero column count counts as one column');
});

test('card backgrounds are a colour, a gradient or a small still, never video', () => {
  assert.equal(cardBackground(null), '#000000');
  assert.equal(cardBackground({ background_type: 'solid', background_color: '#123456' }), '#123456');
  assert.equal(
    cardBackground({ background_type: 'gradient', background_start_color: '#000', background_end_color: '#fff', background_direction: 'horizontal' }),
    'linear-gradient(90deg, #000, #fff)'
  );
  assert.equal(
    cardBackground({ background_type: 'gradient', background_start_color: '#000', background_end_color: '#fff', background_direction: 'circular' }),
    'radial-gradient(circle, #000, #fff)'
  );
  assert.equal(
    cardBackground({ background_type: 'image', background_color: '#111', bg_url: '/api/themes/A%20B/bg?v=3' }),
    'linear-gradient(rgba(0, 0, 0, 0.3), rgba(0, 0, 0, 0.3)), #111 url("/api/themes/A%20B/bg?v=3&w=320") center / cover no-repeat'
  );
  assert.equal(cardBackground({ background_type: 'image', background_color: '#111', bg_url: null }), '#111');
  assert.equal(cardBackground({ background_type: 'video', background_color: '#222', bg_url: '/api/themes/V/bg' }), '#222');
});

test('text colour and file names', () => {
  assert.equal(cardTextColor(null), '#ffffff');
  assert.equal(cardTextColor({ font_main_color: '#ffff00' }), '#ffff00');
  assert.equal(baseName('C:\\Users\\EPC\\Videos\\intro.mp4'), 'intro.mp4');
  assert.equal(baseName('/home/a/b.mov'), 'b.mov');
  assert.equal(baseName(null), '');
});

test('theme colours: only plain CSS colours reach the inline style', () => {
  for (const ok of ['#000', '#FFFFFF', '#11223344', '#abcd', 'black', 'transparent', 'rgb(1, 2, 3)', 'rgba(0,0,0,0.5)', 'rgb(0 0 0 / 50%)', 'hsl(120deg, 50%, 40%)']) {
    assert.equal(cssColor(ok), ok, ok);
  }
  for (const bad of [
    '',
    null,
    42,
    '#12',
    '#1234567',
    'red; position: fixed; inset: 0',
    'red;background-image:url(http://x/y)',
    'url(http://x/y)',
    'rgb(0,0,0); color: red',
    'var(--x)',
    'red/**/',
    'expression(alert(1))',
    'rgb(1,2,3) url(x)'
  ]) {
    assert.equal(cssColor(bad), '#000000', String(bad));
  }
  assert.equal(cssColor('  #fff  '), '#fff');
  const t0 = Date.now();
  assert.equal(cssColor(`rgb(${'1'.repeat(5000)}`), '#000000');
  assert.ok(Date.now() - t0 < 50);
  assert.equal(cssColor('nope;', '#ffffff'), '#ffffff');
});

test('card background and text colour drop a theme colour that is not a colour', () => {
  const evil = 'red; position: fixed; inset: 0; z-index: 99';
  assert.equal(cardBackground({ background_type: 'solid', background_color: evil }), '#000000');
  assert.equal(
    cardBackground({ background_type: 'gradient', background_color: '#222', background_start_color: evil, background_end_color: '#fff', background_direction: 'circular' }),
    'radial-gradient(circle, #222, #fff)'
  );
  assert.ok(!cardBackground({ background_type: 'image', background_color: evil, bg_url: '/x.png' }).includes(';'));
  assert.equal(cardTextColor({ font_main_color: evil }), '#ffffff');
});

test('cards draw text in the theme box, larger only while it still fits', async () => {
  const { cardTextBox, cardFontSize, cardTextParts, lineLengths, CARD_TEXT_MAX } = await import('./slideGrid.js');
  const theme = {
    font_main_x: 100, font_main_y: 50, font_main_width: 1720, font_main_height: 980,
    font_main_size: 40, horizontal_align: 3, vertical_align: 1, font_main_bold: true, font_main_name: 'Arial'
  };
  const box = cardTextBox(theme);
  assert.equal(box.align, 'justify');
  assert.equal(box.valign, 'safe center');
  assert.ok(Math.abs(box.size - 2.78) < 0.01);
  // A short song line gets the readable size, a full Bible slide stays near the theme's size.
  assert.equal(cardFontSize(lineLengths('Amazing grace'), box), CARD_TEXT_MAX);
  // Two long lines wrap rather than being tiny.
  assert.ok(cardFontSize(lineLengths('Amazing grace, how sweet the sound\nThat saved a wretch like me'), box) > 7.5);
  const verse = 'a'.repeat(320);
  const s = cardFontSize(lineLengths(verse), box);
  assert.ok(s < CARD_TEXT_MAX && s >= box.size, String(s));
  // The estimate fits: lines * size * line height within the box.
  const perLine = box.width / (0.56 * s);
  assert.ok(Math.ceil(320 / perLine) * s * box.lineHeight <= box.heightCqw);
  // Verse numbers stay superscript; other tags go.
  const strip = (t) => t.replace(/\{\/?(b|su)\}/g, '');
  assert.deepEqual(cardTextParts('{su}13{/su} {b}защото{/b}', strip), [
    { sup: true, t: '13' },
    { sup: false, t: ' защото' }
  ]);
  // No theme: OpenWorship's default box, centred.
  assert.equal(cardTextBox(null).align, 'center');
});
