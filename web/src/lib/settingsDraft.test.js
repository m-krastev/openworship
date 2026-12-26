import { test } from 'node:test';
import assert from 'node:assert/strict';
import { changedSettings, copySettings, followSettings, wholeNumbers } from './settingsDraft.js';

test('copySettings is a deep copy', () => {
  const s = { a: 1, tags: [{ k: 'x' }] };
  const c = copySettings(s);
  c.tags[0].k = 'y';
  assert.equal(s.tags[0].k, 'x');
  assert.equal(copySettings(null), null);
});

test('changedSettings: only what the operator changed', () => {
  const base = { all_caps: false, obs_text_files: false, shortcuts: {}, custom_format_tags: [], alert_font_size: 40 };
  const draft = { ...copySettings(base), obs_text_files: true, custom_format_tags: [{ start_tag: '{x}' }] };
  assert.deepEqual(changedSettings(base, draft), { obs_text_files: true, custom_format_tags: [{ start_tag: '{x}' }] });
  assert.deepEqual(changedSettings(base, copySettings(base)), {});
});

test('followSettings: new settings come in, except where the operator is changing something', () => {
  const base = { all_caps: false, ccli_number: '', default_theme: 'A', tags: [] };
  const draft = { ...copySettings(base), ccli_number: '76' };
  const now = { ...base, all_caps: true, ccli_number: '1', default_theme: 'B' };
  assert.deepEqual(followSettings(base, draft, now), { all_caps: true, ccli_number: '76', default_theme: 'B', tags: [] });
});

test('wholeNumbers: emptied fields go back, the rest are whole and within limits', () => {
  const base = { default_loop_interval_secs: 8, display_left: 0, display_width: 1920, ccli_number: '' };
  assert.deepEqual(wholeNumbers(base, { ...base, default_loop_interval_secs: null, display_left: -1280.4, display_width: 19 }), {
    ...base,
    display_left: -1280,
    display_width: 320
  });
  assert.equal(wholeNumbers(base, { ...base, default_loop_interval_secs: 999 }).default_loop_interval_secs, 180);
  assert.equal(wholeNumbers({ fade_out_secs: 3 }, { fade_out_secs: 60 }).fade_out_secs, 10);
});
