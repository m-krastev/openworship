// Time-of-day countdowns across a clock change. Run in Bulgaria's time zone (this file's own
// process: node:test runs each file apart), where the clocks go forward an hour on the last
// Sunday of March and back on the last Sunday of October.
process.env.TZ = 'Europe/Sofia';

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { timeOfDayTarget } from './layoutItems.js';

const local = (y, mo, d, h, mi) => new Date(y, mo - 1, d, h, mi).getTime();
const parts = (ms) => {
  const d = new Date(ms);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes()];
};

test('the zone really is Sofia here', () => {
  // EET in winter (UTC+2), EEST in summer (UTC+3).
  assert.equal(new Date(Date.UTC(2026, 0, 15, 12)).getHours(), 14);
  assert.equal(new Date(Date.UTC(2026, 6, 15, 12)).getHours(), 15);
});

test('tomorrow is the next calendar day at that time, over the spring clock change', () => {
  // Saturday 28 March 2026, 23:00; the clocks go forward at 03:00 on Sunday 29 March (a 23 h day).
  const since = local(2026, 3, 28, 23, 0);
  assert.deepEqual(parts(timeOfDayTarget('10:00', since)), [2026, 3, 29, 10, 0]);
  assert.equal(timeOfDayTarget('10:00', since) - since, 10 * 3600 * 1000, 'ten real hours, not eleven');
  assert.deepEqual(parts(timeOfDayTarget('00:30', since)), [2026, 3, 29, 0, 30], 'before the change');
});

test('tomorrow is the next calendar day at that time, over the autumn clock change', () => {
  // Saturday 24 October 2026, 23:00; the clocks go back at 04:00 on Sunday 25 October (a 25 h day).
  const since = local(2026, 10, 24, 23, 0);
  assert.deepEqual(parts(timeOfDayTarget('10:00', since)), [2026, 10, 25, 10, 0]);
  assert.equal(timeOfDayTarget('10:00', since) - since, 12 * 3600 * 1000, 'twelve real hours, not eleven');
});

test('the same day stays the same day on a clock-change day', () => {
  const since = local(2026, 3, 29, 9, 0);
  assert.deepEqual(parts(timeOfDayTarget('10:00', since)), [2026, 3, 29, 10, 0]);
  assert.equal(timeOfDayTarget('10:00', since) - since, 3600 * 1000);
});
