import test from 'node:test';
import assert from 'node:assert/strict';
import { buildSlideDeck } from './slideDeck.js';

const t = (k) => k;
const slide = (tag, text, extra = {}) => ({ id: tag, tag, text, raw_text: text, footer: null, section_type: 'verse', ...extra });
const song = { id: 's', kind: 'song', title: 'Велик <е> Бог', slides: [slide('V1', 'едно\n{st}две{/st} & три', { footer: 'Автор' }), slide('C1', 'x'), slide('V2', 'y')] };
const O = { title: '', per_page: 2, deck_notes: false, deck_captions: true };
const count = (html, what) => html.split(what).length - 1;
const theme = { background_type: 'image', background_color: '#112233', bg_url: '/api/themes/a/bg?v=1', font_main_name: 'Georgia', font_main_size: 60, font_main_color: '#ffff00', font_main_width: 1700, font_main_height: 900, font_main_x: 100, font_main_y: 50, font_footer_size: 12, font_footer_x: 0, font_footer_y: 1000, font_footer_width: 1900, font_footer_height: 80 };

test('as many pages as there are slides for them, and the paper lies as the slides do', () => {
  const pages = (o) => {
    const d = buildSlideDeck([song, song], { ...O, ...o }, { t });
    return [count(d.body, 'class="page"'), count(d.body, 'class="slide"'), d.page.w > d.page.h, /size: (\d+)mm/.exec(d.css)[1]];
  };
  assert.deepEqual(pages({ per_page: 1 }), [6, 6, true, '297']);
  assert.deepEqual(pages({ per_page: 2 }), [3, 6, false, '210']);
  assert.deepEqual(pages({ per_page: 4 }), [2, 6, true, '297']);
  assert.deepEqual(pages({ per_page: 4, deck_notes: true }), [2, 6, false, '210']);
  // Anything else (an older or a hand-made setting): two.
  assert.equal(pages({ per_page: 7 })[0], 3);
  assert.match(buildSlideDeck([], O, { t }).body, /print_empty/);
});

test('everything fits on its page, whichever way', () => {
  for (const per_page of [1, 2, 4]) for (const deck_notes of [false, true]) {
    const { css, page } = buildSlideDeck([song], { ...O, per_page, deck_notes }, { t });
    const w = Number(/\.slide \{[^}]*width: ([\d.]+)mm/.exec(css)[1]);
    const cols = Number(/repeat\((\d), 1fr\); grid-template-rows/.exec(css)[1]);
    assert.ok(cols * w + (cols - 1) * 7 + (deck_notes ? 45 : 0) <= page.w - 20, `${per_page} ${deck_notes}: wide`);
    assert.ok((per_page / cols) * ((w * 9) / 16 + 6) <= page.h - 20, `${per_page} ${deck_notes}: high`);
  }
});

test('a slide has its theme, its words as text with their tags, and its footer', () => {
  const { body } = buildSlideDeck([song], { ...O, per_page: 1 }, { t, themeFor: () => theme });
  assert.match(body, /<img class="back" src="\/api\/themes\/a\/bg\?v=1&amp;w=1920"/);
  assert.match(body, /font-family: &quot;Georgia&quot;/);
  assert.match(body, /едно<br\s*\/?>/);
  assert.match(body, /<(strong|b|span)[^>]*>две<\/(strong|b|span)> &amp; три/);
  assert.match(body, />Автор<\/div>/);
  assert.match(body, /1\. |<span class="title">Велик &lt;е&gt; Бог/);
  assert.match(buildSlideDeck([song], { ...O, per_page: 4 }, { t, themeFor: () => theme }).body, /w=960/);
});

test('capitals for songs only, slide numbers, two languages, evened lines', () => {
  const custom = { ...song, kind: 'custom' };
  assert.match(buildSlideDeck([song], O, { t, allCaps: true }).body, /text-transform: uppercase/);
  assert.doesNotMatch(buildSlideDeck([custom], O, { t, allCaps: true }).body, /uppercase/);
  const numbers = buildSlideDeck([song], O, { t, slideNumbers: true }).body;
  assert.match(numbers, />Автор \(1\/3\)<\/div>/);
  assert.match(numbers, />2\/3<\/div>/);
  assert.match(buildSlideDeck([{ ...song, slides: [slide('1', 'a', { second_text: 'b' })] }], O, { t }).body, /class="dual"><div>a<\/div><div>b<\/div>/);
  assert.match(buildSlideDeck([song], O, { t, balance: true }).body, /class="box balanced"/);
});

test('pictures, presentations, films and web pages', () => {
  const picture = { id: 'i', kind: 'image', title: 'Обяви', slides: [slide('1', 'a.jpg', { image: '/x/a b.jpg' })] };
  assert.match(buildSlideDeck([picture], O, { t, imageBackground: '#123456' }).body, /background: #123456"><img class="picture" src="\/api\/pictures\/file\?w=1920&amp;path=%2Fx%2Fa%20b\.jpg"/);
  const film = { id: 'm', kind: 'media', title: 'clip.mp4', media_path: '/v/clip.mp4', slides: [slide('▶', '')] };
  const web = { id: 'w', kind: 'web', title: 'Страница', slides: [slide('1', '')] };
  assert.match(buildSlideDeck([film, web], O, { t }).body, /class="name">clip\.mp4<[\s\S]*class="name">Страница</);
});

test('notes beside the slides, and the items placed on them', () => {
  const ctx = { t, notesFor: (item, i) => (i === 0 ? ['Капо 2', '<тихо>'] : []), placedFor: (item, i) => (i === 1 ? [{ id: 'a', type: 'text', text: 'Добре <дошли>', x: 0, y: 0, w: 50, h: 20, style: {} }] : undefined) };
  const { body } = buildSlideDeck([song], { ...O, deck_notes: true }, ctx);
  assert.match(body, /<div class="notes"><p>Капо 2<\/p><p>&lt;тихо&gt;<\/p><\/div>/);
  assert.match(body, /class="placed"[^>]*><span>Добре &lt;дошли&gt;</);
  assert.doesNotMatch(buildSlideDeck([song], O, ctx).body, /class="notes"/);
  assert.doesNotMatch(buildSlideDeck([song], { ...O, deck_captions: false }, ctx).body, /class="caption"/);
});
