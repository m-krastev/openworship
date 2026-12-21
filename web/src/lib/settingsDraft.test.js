import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copySettings, settingsToSave } from './settingsDraft.js';

test('copySettings is a deep copy', () => {
  const s = { a: 1, tags: [{ k: 'x' }] };
  const c = copySettings(s);
  c.tags[0].k = 'y';
  assert.equal(s.tags[0].k, 'x');
  assert.equal(copySettings(null), null);
});

test('settingsToSave keeps changes made elsewhere and the operator’s edits', () => {
  const base = { all_caps: false, obs_text_files: false, shortcuts: {}, alert_font_size: 40, custom_format_tags: [] };
  const draft = { ...copySettings(base), obs_text_files: true, custom_format_tags: [{ start_tag: '{x}' }] };
  // Meanwhile: a shortcut was rebound and the alert size changed from another console.
  const latest = { ...base, shortcuts: { blank: ['B', ''] }, alert_font_size: 50, obs_text_folder: 'D:\\obs' };
  assert.deepEqual(settingsToSave(base, draft, latest), {
    all_caps: false,
    obs_text_files: true,
    shortcuts: { blank: ['B', ''] },
    alert_font_size: 50,
    custom_format_tags: [{ start_tag: '{x}' }],
    obs_text_folder: 'D:\\obs'
  });
});

test('settingsToSave: an edit back to the original value is not a change', () => {
  const base = { all_caps: false };
  const latest = { all_caps: true };
  assert.deepEqual(settingsToSave(base, { all_caps: false }, latest), { all_caps: true });
  assert.deepEqual(settingsToSave(base, { all_caps: true }, latest), { all_caps: true });
});

test('settingsToSave without the current settings saves the draft', () => {
  assert.deepEqual(settingsToSave(null, { a: 1 }, null), { a: 1 });
  assert.deepEqual(settingsToSave(null, { a: 1 }, { a: 0, b: 2 }), { a: 1, b: 2 });
});
