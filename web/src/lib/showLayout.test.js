import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  LAYOUTS,
  SPLITS,
  clampSplit,
  classicColumns,
  loadWidths,
  saveWidths,
  itemThemeName,
  keepEqual,
  liveServiceIndex,
  loadLayout,
  loadSplit,
  whatNext,
  saveLayout,
  saveSplit,
  sectionButtons,
  sectionKeyAt,
  showBlockHeight,
  liveSlideIn,
  showClick,
  sectionKeyActions
} from './showLayout.js';
import { sectionColor } from './chords.js';
import { SHOW_STRINGS } from './i18n_show.js';
import { tr } from './i18n.js';

function memoryStorage() {
  const m = new Map();
  return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), m };
}

const slide = (tag, section_type = 'verse') => ({ tag, section_type, text: tag });
const song = (id, tags) => ({
  id,
  kind: 'song',
  title: id,
  slides: tags.map((t) => slide(t, { V: 'verse', C: 'chorus', B: 'bridge', P: 'pre_chorus' }[t[0]] || 'other'))
});

test('Classic is the default layout and the choice is remembered per device', () => {
  const s = memoryStorage();
  assert.deepEqual(LAYOUTS, ['classic', 'show']);
  assert.equal(loadLayout(s), 'classic');
  saveLayout('show', s);
  assert.equal(loadLayout(s), 'show');
  saveLayout('bogus', s); // ignored
  assert.equal(loadLayout(s), 'show');
  s.setItem('ow_console_layout', 'weird');
  assert.equal(loadLayout(s), 'classic');
  // No storage at all (or one that throws) still works.
  assert.equal(loadLayout(null), 'classic');
  const throwing = { getItem: () => { throw new Error('x'); }, setItem: () => { throw new Error('x'); } };
  assert.equal(loadLayout(throwing), 'classic');
  assert.doesNotThrow(() => saveLayout('show', throwing));
});

test('section buttons: one per tag, in order of first appearance, with the first slide', () => {
  // A verse split over two slides keeps one tag (OpenLP's forced split), the chorus repeats.
  const it = song('s', ['V1', 'V1', 'C1', 'V2', 'C1', 'B1', 'C1']);
  const b = sectionButtons(it);
  assert.deepEqual(b.map((x) => x.tag), ['V1', 'C1', 'V2', 'B1']);
  assert.deepEqual(b.map((x) => x.index), [0, 2, 3, 5]);
  assert.deepEqual(b.map((x) => x.count), [2, 3, 1, 1]);
  assert.equal(b[1].color, sectionColor('chorus'));
  assert.equal(b[3].color, sectionColor('bridge'));
});

test('column widths: remembered per device, nonsense left out, usual ones when none is chosen', () => {
  const s = memoryStorage();
  assert.deepEqual(loadWidths(s), {});
  saveWidths({ classic_library: 320, classic_preview: 0.4 }, s);
  assert.deepEqual(loadWidths(s), { classic_library: 320, classic_preview: 0.4 });
  s.setItem('ow_console_columns', '{"classic_library":"wide","show_left":5,"other":3,"classic_preview":7}');
  assert.deepEqual(loadWidths(s), { classic_preview: 0.9, show_left: 100 });
  s.setItem('ow_console_columns', 'null');
  assert.deepEqual(loadWidths(s), {});
  s.setItem('ow_console_columns', '{oops');
  assert.deepEqual(loadWidths(s), {});
});

test('Classic has a bar between every two columns, whichever are shown', () => {
  const all = { library: true, preview: true, live: true, service: true };
  assert.equal(classicColumns(all).split(' 8px ').length, 4);
  assert.match(classicColumns(all, { classic_library: 320, classic_preview: 0.4 }), /^minmax\(240px, 320px\) 8px .*0\.4fr\) 8px .*0\.6fr\) 8px minmax\(220px, 300px\)$/);
  // Alone in the middle, a panel has the whole of it.
  assert.match(classicColumns({ ...all, live: false }, { classic_preview: 0.4 }), / 1fr\) 8px minmax\(220px, 300px\)$/);
});

test('section buttons only for songs with two or more sections', () => {
  assert.deepEqual(sectionButtons(null), []);
  assert.deepEqual(sectionButtons(song('one', ['V1', 'V1'])), []);
  assert.deepEqual(sectionButtons({ kind: 'bible', slides: [slide('3:16'), slide('3:17')] }), []);
  assert.deepEqual(sectionButtons({ kind: 'custom', slides: [slide('1'), slide('2')] }), []);
  // Empty tags never make a button (the server route needs a tag).
  assert.deepEqual(sectionButtons(song('e', ['', ' ', 'V1', 'C1'])).map((x) => x.tag), ['V1', 'C1']);
});

test('section keys compare like the server: ASCII upper case only', () => {
  const it = song('s', ['v1', 'V1', 'C1']);
  assert.deepEqual(sectionButtons(it).map((x) => x.tag), ['v1', 'C1']);
  assert.equal(sectionKeyAt(it, 1), 'V1');
  assert.equal(sectionKeyAt(it, 9), '');
  // Cyrillic custom labels are left as they are (Rust's to_ascii_uppercase).
  const cy = { kind: 'song', slides: [slide('ст', 'custom'), slide('Ст', 'custom')] };
  assert.equal(sectionButtons(cy).length, 2);
});

test('the key shown on each section button', () => {
  const acts = [
    { id: 'tag_v1', tag: 'V1' },
    { id: 'tag_v2', tag: 'V2' },
    { id: 'tag_c', tag: 'C' },
    { id: 'tag_b', tag: 'B' },
    { id: 'go_live' }
  ];
  const one = sectionButtons(song('s', ['V1', 'C1', 'V2', 'C1', 'B1']));
  assert.deepEqual(sectionKeyActions(one, acts), { V1: 'tag_v1', V2: 'tag_v2', C1: 'tag_c', B1: 'tag_b' });
  // Two choruses: "C" could mean either, so neither shows it. With no V1, "1" reaches V10 (the
  // server's prefix match); with a V1 too, only V1 gets it.
  const two = sectionButtons(song('t', ['V10', 'C1', 'C2']));
  assert.deepEqual(sectionKeyActions(two, acts), { V10: 'tag_v1' });
  const both = sectionButtons(song('u', ['V10', 'V1']));
  assert.deepEqual(sectionKeyActions(both, acts), { V1: 'tag_v1' });
});

test('the live service row', () => {
  const svc = [song('a', ['V1']), song('b', ['V1']), song('a2', ['V1'])];
  assert.equal(liveServiceIndex(svc, 1, svc[1]), 1);
  assert.equal(liveServiceIndex(svc, null, svc[2]), 2);
  assert.equal(liveServiceIndex(svc, 0, svc[2]), 2, 'a stale active index is not trusted');
  assert.equal(liveServiceIndex(svc, 0, { id: 'library' }), -1);
  assert.equal(liveServiceIndex(svc, 0, null), -1);
});

test('a click in the Show grid steps the live item or puts another item live', () => {
  const svc = [song('a', ['V1', 'C1']), song('b', ['V1', 'C1', 'V2'])];
  assert.deepEqual(showClick(svc, 0, 1, 0, svc[0]), { type: 'slide', index: 1 });
  assert.deepEqual(showClick(svc, 1, 2, 0, svc[0]), { type: 'live', item: svc[1], index: 2 });
  assert.deepEqual(showClick(svc, 1, 0, -1), { type: 'live', item: svc[1], index: 0 });
  assert.equal(showClick(svc, 5, 0, 0), null);
  assert.equal(showClick(svc, 0, 7, 0), null);
});

test('after Undo in the service, Live can have the same item in another order', () => {
  const slide = (id, tag, raw_text = id) => ({ id, tag, raw_text });
  const row = { id: 'a', slides: [slide('x', 'V1'), slide('y', 'C1'), slide('z', 'V2')] };
  const live = { id: 'a', slides: [slide('y', 'C1'), slide('x', 'V1'), slide('z', 'V2')] };
  // What is clicked goes on the screen, from the service as it is.
  assert.deepEqual(showClick([row], 0, 0, 0, live), { type: 'live', item: row, index: 0 });
  assert.deepEqual(showClick([row], 0, 2, 0, live), { type: 'slide', index: 2 });
  // And the mark is on the slide that is on the screen, or on none.
  assert.deepEqual([0, 1, 2].map((i) => liveSlideIn(row, live, i)), [1, 0, 2]);
  assert.equal(liveSlideIn(row, { slides: [slide('x', 'V1', 'other words')] }, 0), -1);
  assert.equal(liveSlideIn(undefined, live, 0), -1);
});

test('what the Next key does, and which service item comes after', () => {
  const svc = [song('a', ['V1', 'C1']), song('empty', []), song('b', ['V1'])];
  const next = (row, item, slideIndex, settings, active = row) => {
    const n = whatNext(svc, active, row, item, slideIndex, settings);
    return [n.key, n.card && `${n.card.item.id}/${n.card.index}`, n.item?.item.id ?? null];
  };
  // The same as live_next in src/state.rs, for each setting.
  assert.deepEqual(next(0, svc[0], 0, {}), ['slide', 'a/1', 'empty']);
  assert.deepEqual(next(0, svc[0], 1, {}), ['stay', null, 'empty']);
  assert.deepEqual(next(0, svc[0], 1, { slide_wrap_mode: 'remain' }), ['stay', null, 'empty']);
  assert.deepEqual(next(0, svc[0], 1, { slide_wrap_mode: 'wrap' }), ['start', 'a/0', 'empty']);
  assert.deepEqual(next(2, svc[2], 0, { slide_wrap_mode: 'wrap' }), ['stay', null, null]);
  assert.deepEqual(next(1, svc[1], 0, { slide_wrap_mode: 'next_item' }), ['item', 'b/0', 'b']);
  assert.deepEqual(next(2, svc[2], 0, { slide_wrap_mode: 'next_item' }), ['stay', null, null]);
  // A passage goes on with the Bible's next verse, whatever the setting says.
  const passage = { ...song('p', ['1']), kind: 'bible' };
  passage.slides[0].bible_meta = { verse: 1 };
  assert.deepEqual(next(-1, passage, 0, { slide_wrap_mode: 'wrap' }, 0), ['verse', null, 'empty']);
  assert.deepEqual(next(-1, passage, 0, { seamless_verse_stepping: false }, 0), ['stay', null, 'empty']);
  // From the library over the first item: the service goes on after that one.
  assert.deepEqual(next(-1, song('lib', ['V1']), 0, {}, 0), ['stay', null, 'empty']);
  // Nothing is live yet.
  assert.deepEqual(next(-1, null, 0, {}, null), [null, null, 'a']);
});

test('item themes follow the server: pictures, song level, Bible theme, default', () => {
  const settings = { theme_level: 'song', default_theme: 'Def', bible_theme: 'Bib' };
  const all = new Set(['Def', 'Bib', 'Own', 'Pics']);
  const exists = (n) => all.has(n);
  assert.equal(itemThemeName({ kind: 'song', theme_name: 'Own' }, settings, exists), 'Own');
  assert.equal(itemThemeName({ kind: 'song', theme_name: 'Gone' }, settings, exists), 'Def');
  assert.equal(itemThemeName({ kind: 'song' }, settings, exists), 'Def');
  assert.equal(itemThemeName({ kind: 'bible' }, settings, exists), 'Bib');
  assert.equal(itemThemeName({ kind: 'bible', theme_name: 'Own' }, settings, exists), 'Own');
  assert.equal(itemThemeName({ kind: 'image', theme_name: 'Pics' }, settings, exists), 'Pics');
  assert.equal(itemThemeName({ kind: 'image' }, settings, exists), null);
  const global = { ...settings, theme_level: 'global' };
  assert.equal(itemThemeName({ kind: 'song', theme_name: 'Own' }, global, exists), 'Def');
  assert.equal(itemThemeName({ kind: 'bible', theme_name: 'Own' }, global, exists), 'Bib');
  assert.equal(itemThemeName({ kind: 'song' }, {}, exists), null);
});

test('estimated block heights grow with rows of cards', () => {
  const one = showBlockHeight(600, 3, 136);
  const two = showBlockHeight(600, 5, 136);
  assert.ok(two > one, `${two} > ${one}`);
  assert.equal(showBlockHeight(600, 0, 136), 74);
  // 600 px wide holds 4 cards of 136 px: 8 cards are two rows.
  const h = showBlockHeight(600, 8, 136);
  const cardW = (584 - 3 * 8) / 4;
  assert.equal(h, Math.round(34 + 16 + 2 * ((cardW - 8) * (9 / 16) + 29) + 8));
  // A grid narrower than one card still lays out one column.
  assert.ok(showBlockHeight(50, 2, 136) > 0);
});

test('every Show string is in English and Bulgarian, and reaches tr()', () => {
  assert.deepEqual(Object.keys(SHOW_STRINGS.bg).sort(), Object.keys(SHOW_STRINGS.en).sort());
  for (const k of Object.keys(SHOW_STRINGS.en)) {
    assert.ok(SHOW_STRINGS.bg[k].trim(), k);
    assert.equal(tr('bg', k), SHOW_STRINGS.bg[k]);
    assert.equal(tr('en', k), SHOW_STRINGS.en[k]);
  }
  assert.notEqual(SHOW_STRINGS.bg.mask_black, SHOW_STRINGS.en.mask_black);
});

test('keepEqual keeps unchanged parts of a new snapshot by reference', () => {
  const a = { layers: { slide: { item: song('s1', ['V1', 'C1']), slide_index: 0 } }, service: [song('s1', ['V1', 'C1']), song('s2', ['V1'])], settings: { x: [1, 2] }, n: null };
  const b = JSON.parse(JSON.stringify(a));
  b.layers.slide.slide_index = 1;
  const r = keepEqual(a, b);
  assert.notEqual(r, a, 'something changed: a new top object');
  assert.equal(r.layers.slide.slide_index, 1);
  assert.equal(r.service, a.service, 'service unchanged: the same array');
  assert.equal(r.settings, a.settings);
  assert.equal(r.layers.slide.item, a.layers.slide.item, 'the live item is the same object');
  assert.notEqual(r.layers.slide, a.layers.slide);
  // Nothing changed at all: the previous object itself.
  assert.equal(keepEqual(a, JSON.parse(JSON.stringify(a))), a);
});

test('keepEqual gives new objects only where something changed', () => {
  const a = { service: [song('s1', ['V1', 'C1']), song('s2', ['V1', 'V2'])] };
  const b = JSON.parse(JSON.stringify(a));
  b.service[1].slides[1].text = 'edited';
  const r = keepEqual(a, b);
  assert.equal(r.service[0], a.service[0], 'the untouched item is kept');
  assert.notEqual(r.service[1], a.service[1]);
  assert.equal(r.service[1].slides[0], a.service[1].slides[0], 'its untouched slide is kept');
  assert.equal(r.service[1].slides[1].text, 'edited');
  // Added, removed and reordered entries, keys and type changes.
  assert.deepEqual(keepEqual([1, 2], [1, 2, 3]), [1, 2, 3]);
  assert.deepEqual(keepEqual([1, 2, 3], [1, 2]), [1, 2]);
  assert.deepEqual(keepEqual({ a: 1 }, { a: 1, b: 2 }), { a: 1, b: 2 });
  assert.deepEqual(keepEqual({ a: 1, b: 2 }, { a: 1 }), { a: 1 });
  assert.deepEqual(keepEqual({ a: 1, b: 2 }, { a: 1, c: 2 }), { a: 1, c: 2 });
  assert.deepEqual(keepEqual({ a: [1] }, { a: { 0: 1 } }), { a: { 0: 1 } });
  assert.equal(keepEqual({ a: 1 }, null), null);
  assert.equal(keepEqual(null, 5), 5);
  const x = [song('a', ['V1']), song('b', ['V1'])];
  const y = JSON.parse(JSON.stringify([x[1], x[0]]));
  const ry = keepEqual(x, y);
  assert.equal(ry[0].id, 'b');
  assert.notEqual(ry, x);
});

test('Show splits: defaults, clamped, remembered per device', () => {
  const st = memoryStorage();
  assert.equal(loadSplit('library', st), SPLITS.library);
  assert.equal(loadSplit('preview', st), SPLITS.preview);
  saveSplit('library', 0.3, st);
  assert.equal(loadSplit('library', st), 0.3);
  assert.equal(loadSplit('preview', st), SPLITS.preview);
  // Neither pane can be dragged away.
  saveSplit('preview', 0.99, st);
  assert.equal(loadSplit('preview', st), 0.8);
  saveSplit('library', -1, st);
  assert.equal(loadSplit('library', st), 0.2);
  // Junk in storage, an unknown split, storage that throws: the default.
  st.setItem('ow_show_split_library', 'abc');
  assert.equal(loadSplit('library', st), SPLITS.library);
  saveSplit('nope', 0.5, st);
  assert.equal(st.m.has('ow_show_split_nope'), false);
  const broken = { getItem: () => { throw new Error('denied'); }, setItem: () => { throw new Error('denied'); } };
  assert.equal(loadSplit('preview', broken), SPLITS.preview);
  assert.doesNotThrow(() => saveSplit('preview', 0.5, broken));
  assert.equal(clampSplit('x'), null);
  assert.equal(clampSplit(0.4567), 0.457);
});
