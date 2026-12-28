import test from 'node:test';
import assert from 'node:assert/strict';
import { BOLD, COLOURS, ITALIC, allTags, changeBetween, formatText } from './formatText.js';

/** "^" at both ends of the selection, or once for the cursor. */
const press = (text, tag, options) => {
  const start = text.indexOf('^');
  const t = text.replaceAll('^', '');
  const end = text.lastIndexOf('^') - (text.lastIndexOf('^') > start ? 1 : 0);
  const r = formatText(t, start, end, tag, options);
  return r.start === r.end ? `${r.text.slice(0, r.start)}^${r.text.slice(r.start)}` : `${r.text.slice(0, r.start)}^${r.text.slice(r.start, r.end)}^${r.text.slice(r.end)}`;
};

test('on and off again, with the same words selected', () => {
  const on = press('Велик ^е Бог^!', BOLD);
  assert.equal(on, 'Велик ^{st}е Бог{/st}^!');
  assert.equal(press(on, BOLD), 'Велик ^е Бог^!');
  assert.equal(press('a {st}^b^{/st} c', BOLD), 'a ^b^ c');
  // The spaces around the words stay outside.
  assert.equal(press('a^ b ^c', BOLD), 'a ^{st}b{/st}^ c');
});

test('a part of what has the tag, and what has it in part', () => {
  assert.equal(press('{st}one ^two^ three{/st}', BOLD), '{st}one {/st}^two^{st} three{/st}');
  assert.equal(press('^one {st}two{/st} three^', BOLD), '^{st}one two three{/st}^');
  assert.equal(press('{st}one^ two{/st} three^', BOLD), '{st}one {/st}^{st}two three{/st}^');
});

test('at the cursor: a pair to type in, or out of the one around it', () => {
  assert.equal(press('a ^b', BOLD), 'a {st}^{/st}b');
  assert.equal(press('a {st}^{/st}b', BOLD), 'a ^b');
  assert.equal(press('{st}ab^cd{/st}', BOLD), '{st}ab{/st}^{st}cd{/st}');
});

test('the tags never cross', () => {
  assert.equal(press('^a {it}b^ c{/it}', BOLD), '^{st}a{/st} {it}{st}b{/st}^ c{/it}');
  assert.equal(press('^a {it}b{/it} c^', BOLD), '^{st}a {it}b{/it} c{/st}^');
  assert.equal(press('{st}{it}a ^b^{/it}{/st}', BOLD), '{st}{it}a {/it}{/st}{it}^b^{/it}');
});

test('chords and other tags are never cut', () => {
  assert.equal(press('[G^]Велик [D]е^ Бог', BOLD), '^{st}[G]Велик [D]е{/st}^ Бог');
  assert.equal(press('{i^t}a{/it} b^', BOLD), '^{st}{it}a{/it} b{/st}^');
});

test('each slide and each verse has its own pair', () => {
  assert.equal(press('^a\nb\n[---]\nc^', BOLD), '^{st}a\nb{/st}\n[---]\n{st}c{/st}^');
  const isEnd = (line) => !line.trim() || /^\[Verse/.test(line);
  assert.equal(press('[Verse 1]\n^a\n\n[Verse 2]\nb^', BOLD, { isEnd }), '[Verse 1]\n^{st}a{/st}\n\n[Verse 2]\n{st}b{/st}^');
  assert.equal(press('[Verse 1]\n^{st}a{/st}\n\n[Verse 2]\n{st}b{/st}^', BOLD, { isEnd }), '[Verse 1]\n^a\n\n[Verse 2]\nb^');
});

test('one colour takes the place of another', () => {
  const [yellow, , red] = COLOURS;
  const without = COLOURS.filter((x) => x !== red);
  assert.equal(yellow.start_tag, '{y}');
  assert.equal(press('{y}^a^{/y} b', red, { without }), '^{r}a{/r}^ b');
  assert.equal(press('{y}a ^b^{/y}', red, { without }), '{y}a {/y}^{r}b{/r}^');
});

test('clear: no tags, the chords stay', () => {
  const tags = allTags([{ start_tag: '{hl}', end_tag: '{/hl}' }]);
  assert.equal(press('^{st}[G]Ве{it}лик{/it}{/st} {hl}е{/hl} [Amen]^', null, { tags }), '^[G]Велик е [Amen]^');
  assert.equal(press('{st}{y}a ^b^ c{/y}{/st}', null, { tags }), '{st}{y}a {/y}{/st}^b^{st}{y} c{/y}{/st}');
});

test('the operator’s own tags, and none twice', () => {
  const tags = allTags([{ start_tag: '{st}', end_tag: '{/st}' }, { start_tag: '{x}', end_tag: '' }, { start_tag: '{hl}', end_tag: '{/hl}' }, null]);
  assert.deepEqual(tags.slice(-2).map((x) => x.start_tag), ['{uc}', '{hl}']);
  assert.equal(press('^a^', tags.at(-1), { tags }), '^{hl}a{/hl}^');
  assert.equal(press('^a^', ITALIC, { tags }), '^{it}a{/it}^');
});

test('the smallest change', () => {
  assert.deepEqual(changeBetween('one two', 'one {st}two{/st}'), { from: 4, to: 7, insert: '{st}two{/st}' });
  assert.deepEqual(changeBetween('aa', 'aaa'), { from: 2, to: 2, insert: 'a' });
});
