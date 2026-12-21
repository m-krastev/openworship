import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatSecs, parseTimeOfDay, startTimer, stopTimer, timeOfDayTarget, timerRunning, timerView, WARN_SECS } from './timers.js';

const at = (h, m, s = 0) => {
  const d = new Date(2026, 11, 20, h, m, s, 0);
  return d;
};

test('times are written mm:ss, or h:mm:ss from an hour', () => {
  assert.equal(formatSecs(0), '00:00');
  assert.equal(formatSecs(75), '01:15');
  assert.equal(formatSecs(59 * 60 + 59), '59:59');
  assert.equal(formatSecs(3725), '1:02:05');
  assert.equal(formatSecs(-5), '00:00');
});

test('times of day', () => {
  assert.deepEqual(parseTimeOfDay('10:00'), [10, 0, 0]);
  assert.deepEqual(parseTimeOfDay(' 9:30:15 '), [9, 30, 15]);
  for (const bad of ['', '24:00', '10:60', '10', 'ten', '10:5']) assert.equal(parseTimeOfDay(bad), null, bad);
  // Later today; a few minutes ago stays today (it is over); last night's means tomorrow.
  assert.equal(timeOfDayTarget('11:30', at(10, 0)).getTime(), at(11, 30).getTime());
  assert.equal(timeOfDayTarget('9:55', at(10, 0)).getTime(), at(9, 55).getTime());
  assert.equal(timeOfDayTarget('6:00', at(22, 0)).getDate(), 21);
});

test('a countdown of minutes turns amber at 5:00 and red at 0:00', () => {
  const now = at(10, 0);
  const st = startTimer({ message: 'Hi', show_chords: true }, { kind: 'minutes', minutes: 20, label: 'Sermon' }, now);
  assert.equal(st.message, 'Hi', 'the rest of the stage state stays');
  assert.equal(st.timer_label, 'Sermon');
  assert.equal(st.timer_count_up, false);
  assert.ok(timerRunning(st));
  const v = (ms) => timerView(st, now.getTime() + ms);
  assert.deepEqual(v(0), { text: '20:00', level: 'ok', countUp: false, left: 1200 });
  assert.equal(v((1200 - WARN_SECS - 1) * 1000).level, 'ok');
  assert.equal(v((1200 - WARN_SECS) * 1000).level, 'warn');
  assert.equal(v((1200 - WARN_SECS) * 1000).text, '05:00');
  assert.equal(v(1199_500).text, '00:01');
  assert.equal(v(1200_000).level, 'over');
  assert.equal(v(1200_000).text, '00:00');
  assert.equal(v(1265_000).text, '-01:05', 'overtime');
  assert.equal(startTimer(null, { kind: 'minutes', minutes: 0 }, now), null);
});

test('a countdown to a time of day', () => {
  const now = at(9, 40);
  const st = startTimer({}, { kind: 'until', until: '10:00' }, now);
  assert.equal(timerView(st, now.getTime()).text, '20:00');
  assert.equal(timerView(st, at(9, 56).getTime()).level, 'warn');
  assert.equal(startTimer({}, { kind: 'until', until: 'soon' }, now), null);
});

test('an elapsed timer counts up and warns against its planned length', () => {
  const now = at(11, 0);
  const st = startTimer({}, { kind: 'elapsed', minutes: 30 }, now);
  assert.equal(st.timer_count_up, true);
  const v = (min, s = 0) => timerView(st, now.getTime() + (min * 60 + s) * 1000);
  assert.deepEqual(v(0), { text: '00:00', level: 'ok', countUp: true, left: 1800 });
  assert.equal(v(24, 59).level, 'ok');
  assert.equal(v(25).level, 'warn');
  assert.equal(v(30).level, 'over');
  assert.equal(v(42, 3).text, '42:03');
  // No planned length: it just counts.
  const free = startTimer({}, { kind: 'elapsed', minutes: 0 }, now);
  assert.equal(free.timer_target, null);
  assert.ok(timerRunning(free));
  assert.deepEqual(timerView(free, now.getTime() + 90_000), { text: '01:30', level: 'ok', countUp: true, left: null });
});

test('stopping clears the timer only', () => {
  const st = stopTimer({ message: 'x', timer_target: '2026-12-20T10:00:00Z', timer_started: 'x', timer_count_up: true });
  assert.equal(st.message, 'x');
  assert.equal(timerRunning(st), false);
  assert.equal(timerView(st), null);
  // An old state (before elapsed timers) still shows its countdown.
  assert.equal(timerView({ timer_target: new Date(at(10, 10)).toISOString() }, at(10, 0).getTime()).text, '10:00');
});
