// Run with: (cd web && npm test)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { availableGroups, contentsOf, defaultGroups, formatSize, nameDate, timeOf } from './backups.js';
import { BACKUP_STRINGS } from './i18n_backups.js';

const parts = {
  songs: { fingerprint: 'a', files: 3, bytes: 1500000, count: 480 },
  custom: { fingerprint: 'b', files: 1, bytes: 8192, count: 3 },
  themes: { fingerprint: 'c', files: 261, bytes: 472482, count: 261 },
  theme_files: { fingerprint: 'd', files: 523, bytes: 326111118, stored_in: 'OpenWorship backup 2026-12-01 0915.zip' },
  bibles: { fingerprint: 'e', files: 6, bytes: 56561664, count: 6, stored_in: 'OpenWorship backup 2026-12-01 0915.zip' },
  settings: { fingerprint: 'f', files: 6, bytes: 67825 }
};

test('names and times', () => {
  assert.equal(nameDate('OpenWorship backup 2026-12-21 0930.zip'), '2026-12-21 09:30');
  assert.equal(nameDate('OpenWorship backup 2026-12-21 0930-2.zip'), '2026-12-21 09:30');
  assert.equal(nameDate('holiday.zip'), '');
  assert.equal(timeOf('2026-12-21T09:30:12+02:00'), '09:30');
  assert.equal(timeOf(''), '');
});

test('sizes', () => {
  assert.equal(formatSize(0), '0 B');
  assert.equal(formatSize(800), '800 B');
  assert.equal(formatSize(802884), '784 KB');
  assert.equal(formatSize(11460552), '11 MB');
  assert.equal(formatSize(5 * 1024 * 1024), '5.0 MB');
  assert.equal(formatSize(364542319), '348 MB');
  assert.equal(formatSize(3 * 1024 * 1024 * 1024), '3.0 GB');
});

test('what can be restored', () => {
  assert.deepEqual(availableGroups(parts), ['songs', 'custom', 'themes', 'bibles', 'settings']);
  assert.deepEqual(availableGroups(null), []);
  assert.deepEqual(defaultGroups(parts), ['songs']);
  assert.deepEqual(defaultGroups({ themes: parts.themes }), []);
});

test('contents column', () => {
  assert.deepEqual(contentsOf(parts), [
    { key: 'bk_n_songs', n: 480 },
    { key: 'bk_n_custom', n: 3 },
    { key: 'bk_n_themes', n: 261 },
    { key: 'bk_n_bibles', n: 6, heldIn: '2026-12-01 09:15' },
    { key: 'bk_theme_pictures', heldIn: '2026-12-01 09:15' }
  ]);
});

test('every string is in both languages', () => {
  const en = Object.keys(BACKUP_STRINGS.en).sort();
  const bg = Object.keys(BACKUP_STRINGS.bg).sort();
  assert.deepEqual(bg, en);
  for (const [k, v] of Object.entries(BACKUP_STRINGS.en)) {
    const placeholders = (s) => (s.match(/\{\w+\}/g) || []).sort().join();
    assert.equal(placeholders(BACKUP_STRINGS.bg[k]), placeholders(v), k);
  }
});

test('failures in the operator language', async () => {
  const { failureText } = await import('./backups.js');
  const t = (k) => ({ bk_err_folder_missing: 'Папката я няма' })[k] || k;
  assert.equal(failureText(t, { code: 'folder_missing', error: 'The backup folder X is not there' }), 'Папката я няма');
  assert.equal(failureText(t, { error: 'database is locked' }), 'database is locked');
  assert.equal(failureText(t, null), '');
});
