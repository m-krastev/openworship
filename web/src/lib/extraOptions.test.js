import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { optionText } from './extraOptions.js';
import { PLAYER_STRINGS } from './i18n_player.js';

const t = (key) => PLAYER_STRINGS.en[key] ?? key;

test('every refusal has a sentence with the option in it', () => {
  const src = new URL('../../../src/', import.meta.url);
  if (fs.existsSync(src)) {
    const code = ['extra_options', 'mpv_options', 'youtube/options'].map((f) => fs.readFileSync(new URL(`${f}.rs`, src), 'utf8')).join('\n');
    const codes = new Set([...code.matchAll(/(?:refused\(|code: )"(\w+)"/g)].map((m) => m[1]));
    assert.deepEqual([...codes].sort(), ['no_file', 'no_value', 'not_here', 'not_taken', 'proxy', 'quote']);
    for (const c of codes) assert.ok(`opt_${c}` in PLAYER_STRINGS.en, c);
  }
  assert.deepEqual(optionText(t, '{"code":"not_here","option":"--exec","these":["--proxy","--xff"]}'), { said: '--exec can’t be used here.', these: ['--proxy', '--xff'] });
  assert.deepEqual(optionText(t, 'Bad Gateway'), { said: 'The options could not be saved.', these: [] });
});
