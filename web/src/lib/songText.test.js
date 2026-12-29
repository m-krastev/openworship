import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { SongText, placeHeading, placeSplit } from './songText.js';

const EN = { v: 'Verse', c: 'Chorus', b: 'Bridge', p: 'Pre-Chorus', i: 'Intro', e: 'Ending', o: 'Other' };
const BG = { v: 'Куплет', c: 'Припев', b: 'Бридж', p: 'Предприпев', i: 'Интро', e: 'Край', o: 'Друго' };
const verse = (tag, raw_text, more = {}) => ({ verse_type: tag[0], label: tag.slice(1), raw_text, ...more });
const song = (verses = [verse('v1', '')], names = EN) => new SongText(verses, (type) => names[type]);
/** What a pasted text becomes: "v1:words | c1:words", and its order. */
const paste = (text, s = song()) => {
  const { verses, order } = s.read(text);
  return [verses.map((v) => `${v.verse_type}${v.label}:${v.raw_text.replaceAll('\n', '/')}`).join(' | '), order];
};

test('a song as a text, with headings in the language of the console', () => {
  const s = song([verse('v1', 'Едно\nдве'), verse('c1', 'Три'), verse('b2', 'Четири')], BG);
  assert.equal(s.text, '[Куплет 1]\nЕдно\nдве\n\n[Припев 1]\nТри\n\n[Бридж 2]\nЧетири');
  assert.equal(song().text, '');
});

test('what is not changed comes back exactly as it was', () => {
  const verses = [
    verse('v1', '\r\n[G]One\r\n\r\ntwo  \r\n'),
    verse('v1', 'the same number'),
    verse('c1', 'Chorus:\n[Am7/C]\nHey [Amen]\n[---]\n{st}more{/st}\n[--}{--]\nlast', { lang: 'en' }),
    verse('c2', ''),
    { verse_type: 'x', label: '1a', raw_text: 'Verse 7' },
    verse('c1', 'Chorus:\n[Am7/C]\nHey [Amen]\n[---]\n{st}more{/st}\n[--}{--]\nlast')
  ];
  const s = song(verses);
  assert.equal(s.read(s.text).verses, verses);
  // One word typed at the end: all the others stay as they were, with their line breaks and language.
  const { verses: now, order } = s.read(`${s.text}!`);
  assert.deepEqual(now.slice(0, -1), verses.slice(0, -1));
  assert.equal(now.at(-1).raw_text, `${verses.at(-1).raw_text}!`);
  assert.equal(order, null);
  // A changed verse of such a song has Windows line breaks too, and keeps its language.
  assert.equal(s.read(s.text.replace('One', 'One!')).verses[0].raw_text, '[G]One!\r\n\r\ntwo  ');
  assert.equal(s.read(s.text.replace('[Amen]', '[Amen]!')).verses[2].lang, 'en');
});

test('headings as people write them, in the nine languages', () => {
  const type = (line) => {
    const { verses } = song().read(`${line}\nwords here\n`);
    return verses.length === 1 && verses[0].raw_text === 'words here' ? `${verses[0].verse_type}${verses[0].label}` : null;
  };
  const say = {
    v1: ['[Verse 1]', '[Verse]', 'Verse 1:', 'Verse 1', 'verse:', 'VERSE 1', '[V1]', '[v1]', '1.', '1)', 'Куплет 1:', '1 куплет', '1. Куплет', '---[Verse:1]---', '---[Куплет:1]---', 'Strophe 1', 'Zwrotka 1:', '[Strofă 1]', '[Стих 1]'],
    v12: ['[Verse 12]', '12.', '---[Verse:12]---'],
    c1: ['[Chorus]', 'Chorus:', 'Chorus', 'CHORUS:', '[C1]', '[Chorus 1:]', '(Chorus)', '(Припев)', 'Припев:', 'ПРИПЕВ', 'Рефрен:', '---[Припев:1]---', '---[Chorus:1]---', 'Refrão:', 'Refren:', 'Coro:', '[Refrain]'],
    c2: ['Припев 2:', '[Chorus 2]'],
    b1: ['[Bridge]', 'Bridge:', 'Мост:', '[Бридж 1]', '[B1]', 'Pont:', '[Puente]', 'Ponte:'],
    p1: ['[Pre-Chorus]', 'Pre Chorus:', '[Prechorus 1]', '[P1]', 'Предприпев:', 'Pré-refrain:', 'Przedrefren:'],
    i1: ['[Intro]', '[I1]', 'Интро:', 'Вступление:'],
    e1: ['[Ending]', '[E1]', 'Outro:', 'Край:', 'Zakończenie:', 'Final:'],
    o1: ['[Other 1]', '---[Other:1]---', 'Друго:']
  };
  for (const [want, lines] of Object.entries(say)) for (const line of lines) assert.equal(type(line), want, line);
});

test('the names that the console itself writes', () => {
  const files = fs.readdirSync(new URL('./locales/', import.meta.url)).filter((f) => f.endsWith('.json'));
  const dicts = files.map((f) => JSON.parse(fs.readFileSync(new URL(`./locales/${f}`, import.meta.url), 'utf8')));
  assert.equal(dicts.length, 7);
  for (const names of [EN, BG, ...dicts.map((d) => Object.fromEntries('vcbpieo'.split('').map((x) => [x, d[`verse_type_${x}`]])))]) {
    for (const [type, name] of Object.entries(names)) assert.equal(paste(`[${name} 3]\nx`)[0], `${type}3:x`, name);
  }
});

test('chords and words of the song are no headings', () => {
  const words = ['[G]', '[C]', '[E]', '[B]', '[Am7/C]', '[C2]', '[E7]', '[B5]', '[G] [D]', '[Amen]', '[x2]', 'Край', 'Мост над реката:', 'Final', 'Господ каза:', '[---]', '[--}{--]', '{st}Chorus{/st}', 'Chorus of angels', '144', 'Refrain from evil'];
  for (const line of words) assert.equal(paste(`[Verse 1]\nfirst\n${line}\nlast`)[0], `v1:first/${line}/last`, line);
  // Where a text has [C1], its [C2] is the second chorus.
  assert.equal(paste('[V1]\na\n[C1]\nb\n[C2]\nc\n[G]\nd')[0], 'v1:a | c1:b | c2:c/[G]/d');
});

test('without headings: stanzas are verses, and the one that comes again is the chorus', () => {
  assert.deepEqual(paste('one\ntwo\n\n\nthree\nfour\n'), ['v1:one/two | v2:three/four', null]);
  assert.deepEqual(paste('a\nb\n\nHey,\nyou\n\nc\nd\n\nhey,  \n You\n\ne\nf\n\nHey,\nyou'), ['v1:a/b | c1:Hey,/you | v2:c/d | v3:e/f', 'v1 c1 v2 c1 v3 c1']);
  // One line that comes again may be anything.
  assert.deepEqual(paste('Amen\n\na\nb\n\nAmen'), ['v1:Amen | v2:a/b | v3:Amen', null]);
  // The chords are kept, whichever has them; other chords make another chorus.
  assert.deepEqual(paste('Hey,\nyou\n\na\nb\n\n[G]Hey,\n[D]you'), ['c1:[G]Hey,/[D]you | v1:a/b', 'c1 v1 c1']);
  assert.deepEqual(paste('[G]Hey,\nyou\n\n[A]Hey,\nyou'), ['v1:[G]Hey,/you | v2:[A]Hey,/you', null]);
  // Two slides of one verse.
  assert.deepEqual(paste('a\n\n[---]\n\nb\n\nc'), ['v1:a/[---]/b | v2:c', null]);
  assert.deepEqual(paste('a\r\nb\r\n\r\nc'), ['v1:a/b | v2:c', null]);
  assert.deepEqual(paste('  \n '), ['v1:', null]);
});

test('parts that come again under their heading give the order', () => {
  const want = ['v1:a | c1:b | v2:c', 'v1 c1 v2 c1'];
  assert.deepEqual(paste('[Verse 1]\na\n\n[Chorus]\nb\n\n[Verse 2]\nc\n\n[Chorus]\nb'), want);
  assert.deepEqual(paste('[Verse 1]\na\n\n[Chorus]\nb\n\n[Verse 2]\nc\n\n[Chorus]\n'), want);
  assert.deepEqual(paste('Verse 1\na\n(Chorus)\nb\nVerse 2\nc\n(Chorus)'), want);
  assert.deepEqual(paste('[Verse]\na\n[Chorus x2]\nb\n[Verse]\nc\n[Chorus] x2'), ['v1:a | c1:b | v2:c', 'v1 c1 c1 v2 c1 c1']);
  // Other words under the same heading without a number: the next one.
  assert.deepEqual(paste('[Chorus]\na\n\n[Chorus]\nb'), ['c1:a | c2:b', null]);
  // With the same number they are one verse of two parts, as in OpenLP.
  assert.deepEqual(paste('---[Verse:1]---\na\n---[Verse:1]---\nb\n---[Chorus:1]---\nc\n---[Verse:1]---\na'), ['v1:a | v1:b | c1:c', 'v1 c1 v1']);
});

test('only the chorus has a heading, as on many lyrics pages', () => {
  assert.deepEqual(paste('a\nb\n\nПрипев:\nc\nd\n\ne\nf\n\nПрипев:\n\ng'), ['v1:a/b | c1:c/d | v2:e/f | v3:g', 'v1 c1 v2 c1 v3']);
  // An empty line under the heading: its words follow, the same ones or those of another chorus.
  assert.deepEqual(paste('a\nb\n\nChorus:\nc\nd\n\ne\nf\n\nChorus:\n\nc\nd'), ['v1:a/b | c1:c/d | v2:e/f', 'v1 c1 v2 c1']);
  assert.deepEqual(paste('a\nb\n\nChorus 1:\nc\nd\n\ne\nf\n\nChorus 2:\n\ng\nh'), ['v1:a/b | c1:c/d | v2:e/f | c2:g/h', null]);
  // Under headings for the verses too, an empty line is part of the verse.
  assert.deepEqual(paste('[Verse 1]\na\n\nb\n\n[Chorus]\nc'), ['v1:a//b | c1:c', null]);
  // Words before the first heading get the number that is free.
  assert.deepEqual(paste('z\n\n[Verse 1]\na\n[Verse 3]\nb')[0], 'v2:z | v1:a | v3:b');
});

test('where the parts are in the text', () => {
  const at = song().read('a\nb\n\nПрипев:\nc\n\ne\n\nПрипев').at;
  assert.deepEqual(at.map((p) => [p.tag, p.line]), [['v1', 0], ['c1', 3], ['v2', 6], ['c1', 8]]);
});

test('a new heading: over the stanza with the cursor, or after one that has its own', () => {
  const put = (text) => {
    const caret = text.indexOf('^');
    const t = text.replace('^', '');
    const heads = song().headings(t);
    const p = placeHeading(t, caret, '[Chorus 1]', (n) => heads.has(n));
    const out = t.slice(0, p.at) + p.insert + t.slice(p.at);
    return out.slice(0, p.caret) + '^' + out.slice(p.caret);
  };
  assert.equal(put('^'), '[Chorus 1]\n^');
  assert.equal(put('a\nb\n\nc\nd^'), 'a\nb\n\n[Chorus 1]\n^c\nd');
  assert.equal(put('a^\nb\n\nc'), '[Chorus 1]\n^a\nb\n\nc');
  assert.equal(put('[Verse 1]\na^\nb\n\n[Verse 2]\nc'), '[Verse 1]\na\nb\n\n[Chorus 1]\n^\n\n[Verse 2]\nc');
  assert.equal(put('[Verse 1]\na^'), '[Verse 1]\na\n\n[Chorus 1]\n^');
  assert.equal(put('a\nb\n\n^'), 'a\nb\n\n[Chorus 1]\n^');
  assert.equal(put('a\n^'), 'a\n\n[Chorus 1]\n^');
});

test('a slide split is a line of its own', () => {
  const put = (text) => {
    const caret = text.indexOf('^');
    const t = text.replace('^', '');
    const p = placeSplit(t, caret);
    const out = t.slice(0, p.at) + p.insert + t.slice(p.at);
    return out.slice(0, p.caret) + '^' + out.slice(p.caret);
  };
  assert.equal(put('a^\nb'), 'a\n[--}{--]\n^b');
  assert.equal(put('a\n^b'), 'a\n[--}{--]\n^b');
  assert.equal(put('a^b'), 'a\n[--}{--]\n^b');
  assert.equal(put('a^'), 'a\n[--}{--]\n^');
});

test('words of the song that look like a heading stay words, also when the line before them is edited', () => {
  const s = song([verse('v1', 'one\n[Chorus]\ntwo\nChorus:\nthree'), verse('c1', '[E7]\nfour')]);
  const read = (text) => paste(text, s)[0];
  let text = s.text.replace('one', 'One!');
  assert.equal(read(text), 'v1:One!/[Chorus]/two/Chorus:/three | c1:[E7]/four');
  // Typed on, letter by letter: a new line above, one less, and tags around many lines at once.
  text = text.replace('two', 'two\nand a half');
  assert.equal(read(text), 'v1:One!/[Chorus]/two/and a half/Chorus:/three | c1:[E7]/four');
  text = text.replace('One!\n', '');
  assert.equal(read(text), 'v1:[Chorus]/two/and a half/Chorus:/three | c1:[E7]/four');
  text = text.replace('two\nand a half', '{st}two\nand a half{/st}').replace('four', '{st}four{/st}');
  assert.equal(read(text), 'v1:[Chorus]/{st}two/and a half{/st}/Chorus:/three | c1:[E7]/{st}four{/st}');
  // A heading typed or pasted now is one.
  assert.equal(read(`${text}\n\n[Verse 2]\nfive`), 'v1:[Chorus]/{st}two/and a half{/st}/Chorus:/three | c1:[E7]/{st}four{/st} | v2:five');
});

test('a chord on a line of its own is a chord, also among short headings', () => {
  assert.deepEqual(paste('[V1]\none\n\n[E7]\ntwo\n\n[C1]\nthree\n\n[B7]\nfour'), ['v1:one//[E7]/two | c1:three//[B7]/four', null]);
  assert.equal(paste('[C1]\na\n\n[C2]\nb\n\n[C3]\nc\n\n[C7]\nd')[0], 'c1:a | c2:b | c3:c | v1:[C7]/d');
  // In the middle of the words of a text that has empty lines between its parts.
  assert.equal(paste('[V1]\na\n\n[C1]\nb\n[C2]\nc')[0], 'v1:a | c1:b/[C2]/c');
});

test('what no formatting reaches over: headings, and the empty lines between parts', () => {
  assert.deepEqual([...song().ends('a\nb\n\n\nc\nd')], [3, 2]);
  assert.deepEqual([...song().ends('[Verse 1]\na\n\nb\n\n[Chorus]\nc')], [0, 5, 4]);
});
