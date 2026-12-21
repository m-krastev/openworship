// Run with: node --test web/src/lib/printService.test.js
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildServiceSheet, songSections, htmlWords, plainWords, formatLength } from './printService.js';
import { tr } from './i18n.js';

const slide = (tag, key, text, raw = text, extra = {}) => ({
  id: tag + Math.random(), tag, openlp_key: key, section_type: 'verse', text, raw_text: raw,
  footer: null, verse_ref: null, bible_meta: null, ...extra
});
const t = (k) => tr('en', k);
const ALL = { title: '', footer: '', slide_text: true, page_break: false, notes: true, media_length: true, copyright: true, chords: false };

const song = {
  id: 's', kind: 'song', title: 'Тук съм да Те хваля', slides: [
    slide('V1', 'v1', 'ДОЙДЕ НА СВЕТА,\nТЪМНИНАТА[--}{--]', '[E]ДОЙДЕ НА СВЕ[B]ТА,\nТЪМ[F#m]НИНАТА[--}{--]'),
    slide('C1', 'c1', 'ТУК СЪМ'),
    slide('V2', 'v2', 'ЦАР ВСЕМОГЪЩ'),
    slide('C1', 'c1', 'ТУК СЪМ')
  ],
  notes: 'Капо 2', authors: 'Author Unknown', copyright: '2010 Hillsong', ccli_number: '5508444'
};

test('song sections print once, repeats show only their tag', () => {
  const secs = songSections(song);
  assert.deepEqual(secs.map((s) => [s.tag, s.repeat]), [['V1', false], ['C1', false], ['V2', false], ['C1', true]]);
});

test('pages of one verse are joined', () => {
  const s = { slides: [slide('V1', 'v1', 'a'), slide('V1', 'v1', 'b'), slide('C1', 'c1', 'c')] };
  const secs = songSections(s);
  assert.equal(secs.length, 2);
  assert.deepEqual(secs[0].texts, ['a', 'b']);
});

test('tags: colours dropped, superscript kept, split markers removed, HTML escaped', () => {
  assert.equal(htmlWords('{r}Свят{/r} <b>\n{su}16{/su} x[--}{--]'), 'Свят &lt;b&gt;<br><sup>16</sup> x');
  assert.equal(plainWords('{y}Да{/y}{br}не[---]'), 'Да\nне');
  assert.equal(plainWords('{gold}a{/gold}', [{ start_tag: '{gold}', end_tag: '{/gold}' }]), 'a');
});

test('lengths look like OpenLP play times', () => {
  assert.equal(formatLength(95), '1:35');
  assert.equal(formatLength(3723), '1:02:03');
  assert.equal(formatLength(null), null);
});

test('whole sheet: songs, Bible, custom, media, notes, footer', () => {
  const bible = {
    id: 'b', kind: 'bible', title: 'Псалми 23:1-2', subtitle: 'Библия 1940', notes: '', slides: [
      slide('23:1', null, 'Господ е Пастир мой', undefined, { bible_meta: { book_id: 19, chapter: 23, verse: 1 } }),
      slide('23:2', null, 'На зелени пасбища', undefined, { bible_meta: { book_id: 19, chapter: 23, verse: 2 } })
    ]
  };
  const custom = { id: 'c', kind: 'custom', title: 'Обяви', notes: '', slides: [slide('1', null, 'Изключете телефоните', undefined, { footer: 'Църквата' })] };
  const media = { id: 'm', kind: 'media', title: 'clip.mp4', notes: '', media_path: 'C:\\v\\clip.mp4', slides: [slide('▶', null, '')] };
  const missing = { ...media, id: 'm2', media_path: '/x/gone.mp4', title: 'gone.mp4' };
  const { html, text } = buildServiceSheet([song, bible, custom, media, missing], { ...ALL, title: 'Неделя', footer: 'Хваление: Иван' }, {
    t, lang: 'bg', lengths: { 'C:\\v\\clip.mp4': 95, '/x/gone.mp4': null }
  });
  assert.match(html, /<title>Неделя<\/title>/);
  assert.match(html, /<div class="tag">C1<\/div><div class="words">\(repeat\)/);
  assert.match(html, /© 2010 Hillsong · CCLI 5508444/);
  assert.doesNotMatch(html, /Author Unknown/);
  assert.match(html, /<sup>1<\/sup>\u00a0Господ е Пастир мой/);
  assert.match(html, /Църквата/);
  assert.match(html, /Playing time:<\/span> <span class="mediaText">1:35/);
  assert.match(html, /<span class="mediaText">unknown/);
  assert.match(html, /Service Notes:<\/span> <span class="customNotesText">Хваление: Иван/);
  assert.match(text, /^Неделя\n\n1\. Тук съм да Те хваля\n\nV1\nДОЙДЕ НА СВЕТА,\nТЪМНИНАТА\n\nC1\nТУК СЪМ\n/);
  assert.match(text, /C1 \(repeat\)/);
  assert.match(text, /Notes: Капо 2/);
  assert.match(text, /1 Господ е Пастир мой/);
});

test('options switch parts off; page breaks only between text items', () => {
  const o = { ...ALL, slide_text: false, notes: false, copyright: false, media_length: false };
  const { body } = buildServiceSheet([song, song], o, { t, lengths: {} });
  assert.doesNotMatch(body, /class="sec"|Капо|Hillsong|newPage/);
  const pb = buildServiceSheet([song, song], { ...ALL, page_break: true }, { t, lengths: {} }).body;
  assert.equal((pb.match(/item item-song newPage/g) || []).length, 1, 'no break before the first item');
});

test('chords go above the words; plain text keeps ChordPro', () => {
  const { html, text } = buildServiceSheet([song], { ...ALL, chords: true }, { t, lengths: {} });
  assert.match(html, /<span class="ch">F#m<\/span><span class="ly">НИНАТА<\/span>/);
  assert.match(text, /\[E\]ДОЙДЕ НА СВЕ\[B\]ТА,/);
});

test('presentations and image items: kind label, page count / picture names (like OpenLP)', () => {
  const pres = {
    id: 'p', kind: 'presentation', title: 'Проповед.pptx', media_path: 'C:\\Users\\x\\Проповед.pptx', notes: '',
    slides: [1, 2, 3].map((n) => slide(String(n), null, '', '', { image: `/cache/p${n}.png` }))
  };
  const renamed = { ...pres, id: 'p2', title: 'Sermon slides', slides: pres.slides.slice(0, 1) };
  const images = {
    id: 'i', kind: 'image', title: 'Обяви', notes: '',
    slides: [slide('1', null, 'a.jpg', 'a.jpg', { image: '/x/a.jpg' }), slide('2', null, 'b.jpg', 'b.jpg', { image: '/x/b.jpg' })]
  };
  const { html, text } = buildServiceSheet([pres, renamed, images], ALL, { t, lang: 'en' });
  assert.match(html, /<span class="kind">Presentation<\/span>/);
  assert.doesNotMatch(html, /<span class="kind">presentation<\/span>/);
  assert.match(html, /<div class="itemMeta">3 pages<\/div>/);
  assert.match(html, /<div class="itemMeta">1 page · Проповед\.pptx<\/div>/);
  assert.match(html, /<span class="kind">Images<\/span>/);
  assert.match(html, /<ol class="imageList">\n<li>a\.jpg<\/li>\n<li>b\.jpg<\/li>/);
  assert.match(text, /1\. Проповед\.pptx\n {3}3 pages/);
  assert.match(text, / {3}- b\.jpg/);
  // Without slide text only the titles remain, as in OpenLP.
  const bare = buildServiceSheet([pres, images], { ...ALL, slide_text: false }, { t, lang: 'en' });
  assert.doesNotMatch(bare.html, /class="itemMeta"|class="imageList"/);
  // Bulgarian labels exist.
  const bg = buildServiceSheet([pres], ALL, { t: (k) => tr('bg', k), lang: 'bg' });
  assert.match(bg.html, /Презентация/);
  assert.match(bg.html, /3 страници/);
});
