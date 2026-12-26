import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { YOUTUBE_STRINGS } from './i18n_youtube.js';
import { tr } from './i18n.js';
import { worthAgain, errorText, failedText, fraction, isRunning, maybeOptions, needsSettings, sizeText } from './youtube.js';

const t = (k) => tr('en', k);

test('every YouTube text is there in English and in Bulgarian', () => {
  assert.deepEqual(Object.keys(YOUTUBE_STRINGS.bg).sort(), Object.keys(YOUTUBE_STRINGS.en).sort());
  for (const [k, bg] of Object.entries(YOUTUBE_STRINGS.bg)) {
    assert.match(bg, /[Ѐ-ӿ]/, k);
    assert.deepEqual(bg.match(/\{\w+\}/g), YOUTUBE_STRINGS.en[k].match(/\{\w+\}/g), k);
    assert.equal(tr('bg', k), bg);
  }
});

test('every reason the server can give has a sentence', () => {
  const dir = new URL('../../../src/youtube/', import.meta.url);
  if (!fs.existsSync(dir)) return; // a copy of web/ on its own
  const code = ['mod', 'program', 'formats', 'link', 'process'].map((f) => fs.readFileSync(new URL(`${f}.rs`, dir), 'utf8').split('#[cfg(test)]\nmod tests {')[0]).join('\n');
  const found = [/Err\("(\w+)"\)/g, /Failed\("(\w+)"/g, /ok_or\("(\w+)"\)/g, /\|_\| "(\w+)"\)/g, /refuse\(\s*StatusCode::\w+, "(\w+)"\)/g, /^\s*\("(\w+)", &\[/gm, /Stopped\("(\w+)"\)/g]
    .flatMap((re) => [...code.matchAll(re)].map((m) => m[1]));
  // Stopping needs no message; an unsupported computer has no button (yt_by_hand).
  const said = new Set(found.filter((c) => c !== 'cancelled' && c !== 'unsupported'));
  assert.ok(said.size > 20, [...said].join(' '));
  for (const c of said) assert.ok(`yt_err_${c}` in YOUTUBE_STRINGS.en, c);
});

test('a failure with extra options', () => {
  const job = { phase: 'failed', error: 'offline', options: true };
  assert.ok(maybeOptions(job) && !maybeOptions({ ...job, options: false }) && !maybeOptions({ ...job, error: 'disk_full' }) && !maybeOptions(null));
  assert.equal(failedText(t, { error: 'option', detail: '--impersonate' }), 'yt-dlp didn’t accept the extra options (--impersonate).');
  // Another device isn't told which.
  assert.equal(failedText(t, { error: 'option', detail: null }), 'yt-dlp didn’t accept the extra options.');
  assert.equal(failedText(t, { error: 'offline', detail: 'words' }), t('yt_err_offline'));
});

test('an unknown answer is a plain sentence, never the raw words', () => {
  assert.equal(errorText(t, 'private'), 'This video is private.');
  assert.equal(errorText(t, 'Traceback (most recent call last)'), t('yt_err_failed'));
  assert.ok(needsSettings('no_program') && !needsSettings('private'));
  assert.ok(worthAgain('offline') && !worthAgain('private') && !worthAgain('no_h264') && !worthAgain('too_big'));
});

test('progress', () => {
  const job = { phase: 'downloading', bytes: 12_400_000, total: 45_000_000 };
  assert.equal(sizeText(t, job), '12 of 45 MB');
  assert.equal(sizeText(t, { ...job, total: 0 }), '12 MB');
  assert.equal(sizeText(t, { ...job, phase: 'joining' }), '');
  assert.equal(fraction({ ...job, bytes: 90_000_000 }), 1);
  assert.equal(fraction({ ...job, total: 0 }), undefined);
  assert.ok(isRunning(job) && !isRunning({ phase: 'done' }) && !isRunning(null));
});
