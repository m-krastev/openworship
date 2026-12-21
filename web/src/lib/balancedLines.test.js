import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderBalancedLines, splitTaggedLines } from './balancedLines.js';

test('each written line is its own block; explicit breaks stay', () => {
  assert.deepEqual(splitTaggedLines('ИМЕТО ГОСПОДНО\nЕ ЯКА КУЛА'), ['ИМЕТО ГОСПОДНО', 'Е ЯКА КУЛА']);
  assert.deepEqual(splitTaggedLines('a{br}b'), ['a', 'b']);
  assert.equal(renderBalancedLines('one\ntwo'), '<div class="ow-line">one</div><div class="ow-line">two</div>');
  assert.deepEqual(splitTaggedLines(''), []);
});

test('an empty line between stanzas keeps its height; a break at the end adds no line', () => {
  assert.equal(
    renderBalancedLines('a\n\nb'),
    '<div class="ow-line">a</div><div class="ow-line"><br></div><div class="ow-line">b</div>'
  );
  assert.deepEqual(splitTaggedLines('a\nb\n'), ['a', 'b']);
});

test('tags across a line break are closed and opened again', () => {
  assert.deepEqual(splitTaggedLines('{y}ПРАВЕДНИЯТ\nТИЧА{/y} ТАМ'), ['{y}ПРАВЕДНИЯТ{/y}', '{y}ТИЧА{/y} ТАМ']);
  assert.deepEqual(splitTaggedLines('{st}{it}a\nb{/it}\nc{/st}'), ['{st}{it}a{/it}{/st}', '{st}{it}b{/it}{/st}', '{st}c{/st}']);
  // "{bl}" is not read as "{b}" + "l}".
  assert.deepEqual(splitTaggedLines('{bl}x\ny{/bl}'), ['{bl}x{/bl}', '{bl}y{/bl}']);
  const html = renderBalancedLines('{y}a\nb{/y}');
  assert.equal((html.match(/<span/g) || []).length, 2);
  assert.equal((html.match(/<\/span>/g) || []).length, 2);
});

test('custom tags and stray end tags', () => {
  const custom = [{ desc: 'Big', start_tag: '{big}', end_tag: '{/big}', start_html: '<span style="font-size: 120%">', end_html: '</span>' }];
  assert.deepEqual(splitTaggedLines('{big}a\nb{/big}', custom), ['{big}a{/big}', '{big}b{/big}']);
  assert.deepEqual(splitTaggedLines('a{/y}\nb'), ['a{/y}', 'b']);
});

test('text is still escaped', () => {
  assert.equal(renderBalancedLines('<b>&'), '<div class="ow-line">&lt;b&gt;&amp;</div>');
});

test('Windows line ends are one break', () => {
  assert.deepEqual(splitTaggedLines('a\r\nb\r\n'), ['a', 'b']);
  assert.deepEqual(splitTaggedLines('a\r\n\r\nb'), ['a', '', 'b']);
  assert.equal(renderBalancedLines('one\r\ntwo'), '<div class="ow-line">one</div><div class="ow-line">two</div>');
});

test('a break followed only by closing tags adds no blank line', () => {
  assert.deepEqual(splitTaggedLines('{y}hello\n{/y}'), ['{y}hello{/y}']);
  assert.deepEqual(splitTaggedLines('{y}hello{br}{/y}'), ['{y}hello{/y}']);
  assert.deepEqual(splitTaggedLines('{y}a\n\n{/y}'), ['{y}a{/y}', '{y}{/y}']);
  assert.equal(renderBalancedLines('{y}hello\n{/y}').match(/ow-line/g).length, 1);
  // a blank line in the middle still counts
  assert.deepEqual(splitTaggedLines('{y}a\n\nb{/y}'), ['{y}a{/y}', '{y}{/y}', '{y}b{/y}']);
});
