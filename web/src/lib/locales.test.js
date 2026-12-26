import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { checkLocale } from './localeCheck.js';
import { BUILT_IN, tr, trCount } from './i18n.js';
import { LANGUAGES, codepageFor, languageTag, pageLanguage, pluralKey } from './locales.js';

const read = (id) => JSON.parse(fs.readFileSync(new URL(`./locales/${id}.json`, import.meta.url), 'utf8'));
const own = LANGUAGES.filter((l) => !BUILT_IN[l.id]);

test('every language in the list has its texts', () => {
  const files = fs.readdirSync(new URL('./locales/', import.meta.url)).map((f) => f.replace('.json', ''));
  assert.deepEqual(files.sort(), own.map((l) => l.id).sort());
});

for (const { id, name } of own) {
  test(`${name}: keys that exist, the same {placeholders}, nothing empty`, (t) => {
    const { missing, unused, wrong } = checkLocale(BUILT_IN, read(id));
    assert.deepEqual(unused, []);
    assert.deepEqual(wrong, []);
    // A new text is in English until somebody translates it.
    t.diagnostic(`${id}: ${missing.length} texts missing`);
  });

  test(`${name}: a form for every number`, () => {
    const texts = read(id);
    // Those a program text counts with trCount; the base text is the form for many.
    for (const key of ['bk_in_folder', 'pcob_items', 'ov_items_many', 'macro_step_count', 'sm_songs_n', 'print_pages', 'slide_many', 'verse_many']) {
      for (const n of [2, 5, 21, 22, 25]) {
        const form = new Intl.PluralRules(id).select(n);
        if (form !== 'other' && form !== 'many') assert.ok(texts[pluralKey(id, n, key)], `${pluralKey(id, n, key)} for ${n}`);
      }
    }
  });
}

test('the page /lyrics speaks every language of the list', () => {
  const page = fs.readFileSync(new URL('../../lyrics.html', import.meta.url), 'utf8');
  const table = new Function(`return ${page.match(/const TEXTS = (\{[\s\S]*?\n  \});/)[1]}`)();
  assert.deepEqual(Object.keys(table).sort(), LANGUAGES.map((l) => l.id).sort());
  for (const [id, texts] of Object.entries(table)) {
    assert.deepEqual(Object.keys(texts), Object.keys(table.en), id);
    assert.ok(Object.values(texts).every(Boolean), id);
  }
});

test('a text that a language lacks is in English', () => {
  assert.equal(tr('de', 'menu_file'), BUILT_IN.en.menu_file, 'its file is not loaded here');
  assert.equal(tr('xx', 'menu_file'), BUILT_IN.en.menu_file);
  assert.equal(tr('bg', 'menu_file'), BUILT_IN.bg.menu_file);
  assert.equal(tr('de', 'no_such_text'), 'no_such_text');
  assert.equal(trCount('en', 1, 'sm_songs_1', 'sm_songs_n'), '1 song');
  assert.equal(trCount('en', 3, 'sm_songs_1', 'sm_songs_n'), '3 songs');
  // A settings file from elsewhere may say anything.
  for (const lang of ['pt_BR', 'xx_', '']) assert.equal(trCount(lang, 3, 'sm_songs_1', 'sm_songs_n'), '3 songs', lang);
});

test('dates, old song files and the page follow the language', () => {
  assert.equal(languageTag('pt-BR'), 'pt-BR');
  assert.equal(languageTag('xx'), 'en-GB');
  for (const { tag } of LANGUAGES) assert.doesNotThrow(() => new Intl.DateTimeFormat(tag));
  assert.deepEqual(['bg', 'ru', 'pl', 'ro', 'de', 'en'].map(codepageFor), ['cp1251', 'cp1251', 'cp1250', 'cp1250', 'cp1252', 'cp1252']);
  assert.deepEqual(['ru', 'en'].map(pageLanguage), ['ru', 'bg']);
});

test('a mistake in a language file is found', () => {
  const source = { en: { a: 'Added {n}.', b: 'Open', c: 'Close' }, bg: { a: '', b: 'Отвори', c: '' } };
  const r = checkLocale(source, { a: 'Hinzugefügt.', b: ' ', x: 'y', a__few: 'Dodano: {n}' });
  assert.deepEqual([r.missing, r.unused, r.wrong.length], [['c'], ['x'], 2]);
});
