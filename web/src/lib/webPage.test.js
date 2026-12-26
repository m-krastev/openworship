import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { WEB_STRINGS } from './i18n_web.js';
import { tr } from './i18n.js';
import { slideHasWords } from './obs.js';
import { buildServiceSheet } from './printService.js';
import { canAdd, canShowAnyway, verdict, wantsWindow } from './webPage.js';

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
