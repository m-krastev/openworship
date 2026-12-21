// Run with: (cd web && npm test)   — plain node:test, no extra dependencies.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_OPENLP_TAGS, renderOpenLpTags, sanitizeTagHtml, stripOpenLpTags } from './formatTags.js';

// The rendered HTML goes into the projector page with {@html}: nothing in it may run script.
// Text is escaped, so every raw "<" starts a real tag: check those.
const unsafe = (html) =>
  [...html.matchAll(/<[^>]*>?/g)].some(
    ([tag]) => !/^<\/?(span|strong|em|b|i|u|s|sup|sub|small|br|p)[\s>]/i.test(tag) || /\son\w+\s*=/i.test(tag) || /javascript:|url\(/i.test(tag)
  );

test("OpenLP's own tags render as before", () => {
  assert.equal(renderOpenLpTags('{r}Red{/r} and {st}bold{/st}'), '<span style="color: red; -webkit-text-fill-color: red">Red</span> and <strong>bold</strong>');
  assert.equal(renderOpenLpTags('x{su}2{/su}{br}y\nz'), 'x<sup>2</sup><br>y<br>z');
  assert.equal(renderOpenLpTags('{p}one{/p}'), '<p style="margin:0">one</p>');
  for (const t of BUILTIN_OPENLP_TAGS) {
    assert.equal(sanitizeTagHtml(t.start_html), t.start_html, t.desc);
    assert.equal(sanitizeTagHtml(t.end_html), t.end_html, t.desc);
  }
});

test('slide text is escaped', () => {
  assert.equal(renderOpenLpTags('<img src=x onerror=alert(1)> & "q"'), '&lt;img src=x onerror=alert(1)&gt; &amp; &quot;q&quot;');
});

test('typical custom tags still work', () => {
  const tags = [
    { start_tag: '{big}', end_tag: '{/big}', start_html: '<span style="font-size: 120%">', end_html: '</span>' },
    { start_tag: '{hl}', end_tag: '{/hl}', start_html: "<span class='hl' style='background-color:#ff0'>", end_html: '</span>' },
    { start_tag: '{i}', end_tag: '{/i}', start_html: '<em>', end_html: '</em>' },
    { start_tag: '{ch}', end_tag: '{/ch}', start_html: '<span style="color: #FFA500; font-weight: bold;">', end_html: '</span>' }
  ];
  assert.equal(renderOpenLpTags('{big}A{/big}', tags), '<span style="font-size: 120%">A</span>');
  assert.equal(renderOpenLpTags('{hl}B{/hl}', tags), '<span class="hl" style="background-color:#ff0">B</span>');
  assert.equal(renderOpenLpTags('{i}C{/i}', tags), '<em>C</em>');
  assert.equal(renderOpenLpTags('{ch}D{/ch}', tags), '<span style="color: #FFA500; font-weight: bold;">D</span>');
});

test('custom tags cannot inject script', () => {
  const evil = [
    { start_tag: '{x}', end_tag: '{/x}', start_html: '<img src=x onerror="alert(1)">', end_html: '<script>alert(2)</script>' },
    { start_tag: '{yy}', end_tag: '{/yy}', start_html: '<span onmouseover=alert(3) style="color:red">', end_html: '</span>' },
    { start_tag: '{z}', end_tag: '{/z}', start_html: '<a href="javascript:alert(4)">', end_html: '</a>' },
    { start_tag: '{ww}', end_tag: '{/ww}', start_html: '<span style="background:url(javascript:alert(5))">', end_html: '</span>' },
    { start_tag: '{v}', end_tag: '{/v}', start_html: '<svg/onload=alert(6)>', end_html: '<iframe srcdoc="<script>alert(7)</script>">' },
    { start_tag: '{u2}', end_tag: '{/u2}', start_html: '<span class="a" title=x onfocus=alert(8) autofocus tabindex=1>', end_html: '</span>' },
    { start_tag: '{q}', end_tag: '{/q}', start_html: '<span style="x" style2=">"><img src=x onerror=alert(9)>', end_html: '' }
  ];
  for (const t of evil) {
    const html = renderOpenLpTags(`${t.start_tag}text${t.end_tag}`, evil);
    assert.ok(!unsafe(html), `${t.start_html} -> ${html}`);
  }
  assert.equal(renderOpenLpTags('{yy}t{/yy}', evil), '<span style="color:red">t</span>');
});

test("one tag's output is never re-read by another tag", () => {
  // Tag B's start string appears inside tag A's HTML; B's HTML would land inside A's attribute.
  const tags = [
    { start_tag: '{a}', end_tag: '{/a}', start_html: '<span class="zzz">', end_html: '</span>' },
    { start_tag: 'zzz', end_tag: '{/b}', start_html: '<span class="x onmouseover=alert(1) y">', end_html: '</span>' }
  ];
  const html = renderOpenLpTags('{a}t{/a}', tags);
  assert.equal(html, '<span class="zzz">t</span>');
});

test('plain text: tags removed, {br} is a line break (OpenLP clean_tags)', () => {
  assert.equal(stripOpenLpTags('{r}Свят{/r}{br}{st}Свят{/st}\nСвят'), 'Свят\nСвят\nСвят');
  assert.equal(stripOpenLpTags('a{BR}b'), 'a\nb');
  assert.equal(stripOpenLpTags('{su}2{/su} x{/uc}'), '2 x');
  assert.equal(stripOpenLpTags('{big}A{/big}', [{ start_tag: '{big}', end_tag: '{/big}' }]), 'A');
  assert.equal(stripOpenLpTags(''), '');
  assert.equal(stripOpenLpTags(null), '');
});
