import { test } from 'node:test';
import assert from 'node:assert/strict';
import { aggregateUsage, buildUsageReportHtml, datePresetRange, formatUsageTime } from './songUsage.js';
import { tr } from './i18n.js';

test('datePresetRange computes 30d, quarter, year, and all-time ranges', () => {
  const ref = new Date(2025, 4, 15); // 2025-05-15 (Q2)
  assert.deepEqual(datePresetRange('30d', ref), { from: '2025-04-16', to: '2025-05-15' });
  assert.deepEqual(datePresetRange('quarter', ref), { from: '2025-04-01', to: '2025-05-15' });
  assert.deepEqual(datePresetRange('year', ref), { from: '2025-01-01', to: '2025-05-15' });
  assert.deepEqual(datePresetRange('all', ref), { from: '', to: '' });
});

test('aggregateUsage groups by song, counts display/printed plays, and sorts by count desc', () => {
  const records = [
    { usage_date: '2025-05-01', usage_time: '10:00:00', title: 'Amazing Grace', authors: 'John Newton', ccl_number: '22025', source: 'display' },
    { usage_date: '2025-05-08', usage_time: '10:05:00', title: 'Велик е Господ', authors: 'Автор', ccl_number: '111', source: 'display' },
    { usage_date: '2025-05-15', usage_time: '10:10:00', title: 'Amazing Grace', authors: 'John Newton', ccl_number: '22025', source: 'printed' },
    { usage_date: '2025-05-22', usage_time: '10:15:00', title: 'amazing grace', authors: 'John Newton', ccl_number: '22025', source: 'display' }
  ];
  const summary = aggregateUsage(records);
  assert.equal(summary.length, 2);
  assert.equal(summary[0].title, 'Amazing Grace');
  assert.equal(summary[0].count, 3);
  assert.equal(summary[0].display_count, 2);
  assert.equal(summary[0].printed_count, 1);
  assert.equal(summary[0].first_date, '2025-05-01');
  assert.equal(summary[0].last_date, '2025-05-22');
  assert.equal(summary[1].title, 'Велик е Господ');
  assert.equal(summary[1].count, 1);
});

test('formatUsageTime trims fractional seconds and seconds', () => {
  assert.equal(formatUsageTime('09:42:15.123456'), '09:42');
  assert.equal(formatUsageTime('10:05'), '10:05');
});

test('buildUsageReportHtml includes church CCLI, period, and table rows', () => {
  const records = [
    { usage_date: '2025-05-01', usage_time: '10:00:00', title: 'Grace & Peace', authors: 'A. Writer', ccl_number: '555', source: 'display' }
  ];
  const summary = aggregateUsage(records);
  const html = buildUsageReportHtml(records, summary, {
    from: '2025-05-01',
    to: '2025-05-31',
    mode: 'summary',
    churchCcli: '987654',
    lang: 'en',
    t: (k) => tr('en', k)
  });
  assert.match(html, /987654/);
  assert.match(html, /2025-05-01 – 2025-05-31/);
  assert.match(html, /Grace &amp; Peace/);
  assert.match(html, /555/);
});
