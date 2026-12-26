import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { WEB_STRINGS } from './i18n_web.js';
import { tr } from './i18n.js';
import { slideHasWords } from './obs.js';
import { buildServiceSheet } from './printService.js';
import { canAdd, canShowAnyway, pointOnPicture, errorText, frameUrl, verdict, wantsWindow } from './webPage.js';

const fine = { url: 'https://example.org/', title: 'x', embeds: true, status: 200, why: null };

test('what the operator is told about a page, and which way is chosen for it', () => {
  assert.deepEqual(verdict(fine), { key: 'web_found_embeds', tone: 'ok' });
  assert.deepEqual(verdict({ ...fine, embeds: false }), { key: 'web_found_window', tone: 'ok' });
  assert.deepEqual(verdict({ ...fine, status: 403 }), { key: 'web_found_refused', tone: 'warn' });
  assert.deepEqual(verdict({ url: 'x', why: 'offline' }), { key: 'web_why_offline', tone: 'warn' });
  assert.equal(verdict(null), null);
  assert.equal(wantsWindow({ ...fine, embeds: false }), true);
  assert.equal(wantsWindow({ url: 'x', why: 'offline' }), false);
  assert.equal(wantsWindow(fine), false);
});

test('a page that does not answer now can be added; one that never will cannot', () => {
  for (const why of [null, 'offline', 'slow', 'certificate', 'redirects', 'not_found']) assert.equal(canAdd({ ...fine, why }), true, why);
  for (const why of ['address', 'own', 'private']) assert.equal(canAdd({ ...fine, why }), false, why);
  assert.equal(canAdd(null), false);
  assert.equal(canShowAnyway('offline'), true);
  for (const why of [null, 'own', 'refuses', 'closed', 'no_browser']) assert.equal(canShowAnyway(why), false, why);
});

test('only a web address gets into the frame on the projector', () => {
  for (const url of ['https://example.org/a', 'http://127.0.0.1:8080/']) assert.equal(frameUrl(url), url);
  for (const url of ['', undefined, 'javascript:alert(1)//@example.org', 'data:text/html,x', '/control', 'example.org/../control', ' https://example.org']) {
    assert.equal(frameUrl(url), 'about:blank', url);
  }
});

test('a refusal is said in words, and so is an error that is not one', () => {
  const t = (k) => tr('en', k);
  assert.equal(errorText(t, 'private'), WEB_STRINGS.en.web_why_private);
  assert.equal(errorText(t, 'Failed to fetch'), 'Error: Failed to fetch');
});

test('every text is there in both languages, also for every reason the server has', () => {
  assert.deepEqual(Object.keys(WEB_STRINGS.bg).sort(), Object.keys(WEB_STRINGS.en).sort());
  for (const k of Object.keys(WEB_STRINGS.en)) {
    assert.match(WEB_STRINGS.bg[k], /[Ѐ-ӿ]/, k);
    assert.equal(tr('en', k), WEB_STRINGS.en[k], `${k} is not hidden by another text`);
    assert.equal(tr('bg', k), WEB_STRINGS.bg[k], `${k} is not hidden by another text`);
  }
  const rust = fs.readFileSync(new URL('../../../src/webpage.rs', import.meta.url), 'utf8');
  const reasons = [...rust.split('pub enum Why {')[1].split('\n}')[0].matchAll(/^ {4}([A-Z]\w+),/gm)].map((m) => m[1].replace(/(?!^)([A-Z])/g, '_$1').toLowerCase());
  assert.ok(reasons.length >= 10);
  const passed = [...rust.split('fn can_be_passed')[1].split('}')[0].matchAll(/Why::([A-Z]\w+)/g)].map((m) => m[1].replace(/(?!^)([A-Z])/g, '_$1').toLowerCase());
  assert.deepEqual(reasons.filter(canShowAnyway).sort(), passed.sort(), 'the button is there where the server listens to it');
  for (const r of reasons) assert.ok(WEB_STRINGS.en[`web_why_${r}`], r);
});

const page = { id: 'w', kind: 'web', title: 'Дарения <онлайн>', subtitle: 'https://example.org/?a=1&b=2', notes: '', slides: [{ tag: 'WWW', text: 'Дарения\nhttps://example.org/' }], web: { url: 'https://example.org/?a=1&b=2', window: false } };

test('the words of a web page item are not lyrics for the stream', () => {
  assert.equal(slideHasWords(page, page.slides[0]), false);
});

test('a printed service names the page and its address', () => {
  const sheet = buildServiceSheet([page], { slide_text: true }, { t: (k) => tr('bg', k), lang: 'bg' });
  assert.match(sheet.text, /1\. Дарения <онлайн>\n {3}https:\/\/example\.org\/\?a=1&b=2/);
  assert.ok(sheet.html.includes('Дарения &lt;онлайн&gt;') && sheet.html.includes('Уеб страница') && sheet.html.includes('?a=1&amp;b=2'));
});

test('a click in the picture is a place on the page, beside the picture it is none', () => {
  // A 4:3 page in a 16:9 box: bars on the left and right.
  const img = { naturalWidth: 800, naturalHeight: 600, getBoundingClientRect: () => ({ left: 10, top: 20, width: 320, height: 180 }) };
  const at = (clientX, clientY) => pointOnPicture(img, { clientX, clientY });
  assert.deepEqual(at(170, 110), { x: 0.5, y: 0.5 });
  assert.deepEqual(at(50, 20), { x: 0, y: 0 });
  assert.deepEqual(at(290, 200), { x: 1, y: 1 });
  assert.equal(at(49, 110), null);
  assert.equal(at(291, 110), null);
});
