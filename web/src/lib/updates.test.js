import { test } from 'node:test';
import assert from 'node:assert/strict';
import { downloadPage, failureKey, noteLines } from './updates.js';
import { UPDATE_STRINGS } from './i18n_updates.js';
import { tr } from './i18n.js';

// The shape of a published release (v0.3.3).
const NOTES = `## Български

- **Видеото се държи като песните.** От раздел „Медия“ то минава през Преглед.
- **Музиката** продължава да свири.
- **Зает порт вече не пречи.**

Обновяване: пуснете новия инсталатор.

## English

- **Videos behave like songs.** They go through Preview, see [the page](https://example.com/x).
- \`Music\` keeps playing.

**Full Changelog**: https://github.com/m-krastev/openworship/compare/v0.3.2...v0.3.3
`;

test('the first lines of the notes, in the console language and without Markdown', () => {
  assert.deepEqual(noteLines(NOTES, 'bg', 2), [
    'Видеото се държи като песните. От раздел „Медия“ то минава през Преглед.',
    'Музиката продължава да свири.'
  ]);
  assert.deepEqual(noteLines(NOTES.replaceAll('\n', '\r\n'), 'en', 9), [
    'Videos behave like songs. They go through Preview, see the page.',
    'Music keeps playing.'
  ]);
});

test('notes in another shape', () => {
  assert.deepEqual(noteLines('## English\n\nHello', 'bg'), ['Hello'], 'the other language is better than nothing');
  assert.deepEqual(noteLines("## What's Changed\n* One\n1. Two\n### More\n- Three\n- Four", 'bg'), ['One', 'Two', 'Three']);
  for (const nothing of ['', null, undefined, '## English\n', '\n\n']) assert.deepEqual(noteLines(nothing, 'en'), []);
  // HTML stays text: the page shows it with its angle brackets.
  assert.deepEqual(noteLines('<img src=x onerror=alert(1)>', 'en'), ['<img src=x onerror=alert(1)>']);
});

test('the download page is ours, and every failure has a sentence', () => {
  for (const lang of ['bg', 'en', 'de']) assert.equal(new URL(downloadPage(lang)).origin, 'https://openworship.hopeforthebalkans.org');
  for (const code of ['offline', 'slow', 'rate_limited', 'bad_answer', '<html>', '']) {
    for (const lang of ['bg', 'en']) assert.notEqual(tr(lang, failureKey(code)), failureKey(code));
  }
  assert.deepEqual(Object.keys(UPDATE_STRINGS.en).sort(), Object.keys(UPDATE_STRINGS.bg).sort());
});
