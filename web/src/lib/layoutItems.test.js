import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_STYLE,
  MAX_ITEMS,
  MAX_TEXT,
  clampNum,
  clampRect,
  clockText,
  countdownTarget,
  countdownText,
  cutText,
  fillTime,
  formatDuration,
  imageWidthFor,
  indexKeys,
  itemBoxStyle,
  itemsEndMs,
  needsTick,
  nextChangeMs,
  newItem,
  normalizeItem,
  normalizeItems,
  normalizeOverlay,
  overlayShown,
  parseTimeOfDay,
  rgba,
  secondsLeft,
  slideRefFor,
  slideRefKey,
  tickerRun,
  tickerSeconds,
  timeOfDayTarget,
  validColor
} from './layoutItems.js';
import { EDITOR_STRINGS } from './i18n_editor.js';
import { tr } from './i18n.js';

const at = (h, m, s = 0) => new Date(2026, 11, 20, h, m, s).getTime();

test('numbers are clamped and rounded, junk falls back to the default', () => {
  assert.equal(clampNum(150, 0, 100, 5), 100);
  assert.equal(clampNum(-3, 0, 100, 5), 0);
  assert.equal(clampNum(12.3456, 0, 100, 5), 12.35);
  assert.equal(clampNum('7', 0, 100, 5), 7);
  assert.equal(clampNum('abc', 0, 100, 5), 5);
  assert.equal(clampNum(NaN, 0, 100, 5), 5);
  assert.equal(clampNum(Infinity, 0, 100, 5), 5);
  assert.equal(clampNum(null, 0, 100, 5), 5);
  assert.equal(clampNum('', 0, 100, 5), 5);
});

test('rectangles stay on the canvas and keep a minimum size', () => {
  assert.deepEqual(clampRect({ x: 90, y: 95, w: 30, h: 20 }), { x: 70, y: 80, w: 30, h: 20 });
  assert.deepEqual(clampRect({ x: -5, y: -5, w: 0, h: 500 }), { x: 0, y: 0, w: 1, h: 100 });
});

test('only plain hex colours pass', () => {
  for (const ok of ['#fff', '#ffff', '#FFFFFF', '#00000080']) assert.ok(validColor(ok), ok);
  for (const bad of ['red', '#ff', '#gggggg', 'url(x)', '#fff;background:url(x)', '', null]) assert.ok(!validColor(bad), String(bad));
});

test('unknown item types and non-picture paths are refused', () => {
  assert.equal(normalizeItem({ type: 'video' }), null);
  assert.equal(normalizeItem(null), null);
  assert.equal(normalizeItem({ type: 'image', image: { path: 'C:\\secret.txt' } }), null);
  assert.ok(normalizeItem({ type: 'image', image: { path: 'C:\\Pics\\Logo.PNG' } }));
  assert.ok(normalizeItem({ type: 'image', image: { path: '' } }), 'an empty picture is a placeholder');
});

test('an item keeps only its own settings, all checked', () => {
  const it = normalizeItem({
    id: 'bad id!',
    type: 'text',
    x: 10, y: 10, w: 50, h: 10,
    text: 'Здравейте',
    style: { color: 'red', font_size: 999, align: 'middle', weight: 750, opacity: 2 },
    countdown: { mode: 'time' },
    clock: { seconds: true }
  });
  assert.match(it.id, /^[A-Za-z0-9_-]{1,40}$/);
  assert.equal(it.style.color, DEFAULT_STYLE.color);
  assert.equal(it.style.font_size, 50);
  assert.equal(it.style.align, 'center');
  assert.equal(it.style.weight, 800);
  assert.equal(it.style.opacity, 1);
  assert.equal(it.countdown, undefined);
  assert.equal(it.clock, undefined);
  assert.equal(it.text, 'Здравейте');
});

test('countdown settings are normalised', () => {
  const it = normalizeItem({ type: 'countdown', countdown: { mode: 'time', time: '25:00', duration: 999999, format: 'ss', at_zero: 'boom' } });
  assert.deepEqual(it.countdown, { mode: 'time', time: '10:00', duration: 86400, format: 'mm:ss', at_zero: 'zero', zero_text: '' });
  const t = normalizeItem({ type: 'ticker', ticker: { speed: 0, loop: false } });
  assert.deepEqual(t.ticker, { speed: 1, loop: false });
});

test('text is cut to the limit by whole characters', () => {
  const long = 'я'.repeat(MAX_TEXT + 10);
  assert.equal(Array.from(cutText(long)).length, MAX_TEXT);
  assert.equal(cutText('😀😀😀', 2), '😀😀');
});

test('lists: at most MAX_ITEMS, unknown types dropped, ids unique', () => {
  const many = Array.from({ length: MAX_ITEMS + 5 }, () => ({ type: 'text', id: 'same' }));
  const out = normalizeItems([{ type: 'nope' }, ...many]);
  assert.equal(out.length, MAX_ITEMS);
  assert.equal(new Set(out.map((i) => i.id)).size, MAX_ITEMS);
});

test('overlays: name trimmed and cut, flags are booleans', () => {
  const o = normalizeOverlay({ id: 'o1', name: '  Начало  ', items: [newItem('countdown')], obs: 1 });
  assert.equal(o.name, 'Начало');
  assert.equal(o.obs, true);
  assert.equal(o.hide_when_done, false);
  assert.equal(o.items.length, 1);
});

test('every new item type is valid', () => {
  for (const type of ['text', 'countdown', 'clock', 'image', 'ticker']) {
    const it = newItem(type, 'x');
    assert.ok(it, type);
    assert.deepEqual(normalizeItem(it), it, `${type} is already normal`);
  }
  assert.equal(newItem('video'), null);
});

test('times of day', () => {
  assert.deepEqual(parseTimeOfDay('10:00'), [10, 0, 0]);
  assert.deepEqual(parseTimeOfDay('9:05'), [9, 5, 0]);
  assert.deepEqual(parseTimeOfDay(' 18:45:30 '), [18, 45, 30]);
  for (const bad of ['24:00', '10:60', '10', '10:5', 'ab:cd', '', null]) assert.equal(parseTimeOfDay(bad), null, String(bad));
});

test('countdown formats', () => {
  assert.equal(formatDuration(0), '00:00');
  assert.equal(formatDuration(65), '01:05');
  assert.equal(formatDuration(75 * 60), '75:00');
  assert.equal(formatDuration(3725, 'h:mm:ss'), '1:02:05');
  assert.equal(formatDuration(59, 'h:mm:ss'), '0:00:59');
  assert.equal(formatDuration(-5), '00:00');
});

test('a countdown to a time of day: today, or tomorrow when it was long ago', () => {
  assert.equal(timeOfDayTarget('10:00', at(9, 30)), at(10, 0));
  assert.equal(timeOfDayTarget('10:00', at(10, 5)), at(10, 0), 'a few minutes late: it has ended');
  const late = at(23, 0);
  assert.equal(timeOfDayTarget('00:30', late), at(0, 30) + 24 * 3600 * 1000, 'after midnight');
  assert.equal(timeOfDayTarget('nope', late), null);
});

test('a duration counts from when it was shown', () => {
  const since = at(9, 0);
  assert.equal(countdownTarget({ mode: 'duration', duration: 300 }, since), since + 300000);
  assert.equal(countdownTarget({ mode: 'time', time: '9:10' }, since), at(9, 10));
  assert.equal(countdownTarget(null, since), null);
});

test('seconds left round up, so zero comes exactly at the end', () => {
  assert.equal(secondsLeft(10000, 9001), 1);
  assert.equal(secondsLeft(10000, 9999), 1);
  assert.equal(secondsLeft(10000, 10000), 0);
  assert.equal(secondsLeft(10000, 20000), 0);
});

test('{time} placeholder', () => {
  assert.equal(fillTime('Начало след {time}', '05:00'), 'Начало след 05:00');
  assert.equal(fillTime('', '05:00'), '05:00');
  assert.equal(fillTime('Начало след', '05:00'), 'Начало след 05:00');
  assert.equal(fillTime('{time} / {time}', '1'), '1 / 1');
});

test('countdown text and what happens at zero', () => {
  const since = at(9, 0);
  const item = (at_zero, zero_text = '') => ({
    type: 'countdown',
    text: 'Начало след {time}',
    countdown: { mode: 'duration', duration: 90, format: 'mm:ss', at_zero, zero_text }
  });
  assert.equal(countdownText(item('zero'), since, since), 'Начало след 01:30');
  assert.equal(countdownText(item('zero'), since, since + 89500), 'Начало след 00:01');
  assert.equal(countdownText(item('zero'), since, since + 90000), 'Начало след 00:00');
  assert.equal(countdownText(item('hide'), since, since + 90000), null);
  assert.equal(countdownText(item('text', 'Добре дошли!'), since, since + 95000), 'Добре дошли!');
  assert.equal(countdownText(item('text', ''), since, since + 95000), null);
});

test('clock: 24 hours, seconds optional', () => {
  const now = at(21, 5, 7);
  assert.equal(clockText({ clock: { seconds: false } }, now), '21:05');
  assert.equal(clockText({ clock: { seconds: true } }, now), '21:05:07');
  assert.equal(clockText({ text: 'Часът е {time}', clock: {} }, at(9, 3)), 'Часът е 09:03');
});

test('an overlay hides itself when its last countdown ends', () => {
  const since = at(9, 0);
  const items = [
    { type: 'countdown', countdown: { mode: 'duration', duration: 60 } },
    { type: 'countdown', countdown: { mode: 'duration', duration: 120 } },
    { type: 'text' }
  ];
  assert.equal(itemsEndMs(items, since), since + 120000);
  assert.equal(itemsEndMs([{ type: 'text' }], since), null);
  const ov = { hide_when_done: true, since_ms: since, items };
  assert.ok(overlayShown(ov, since + 119000));
  assert.ok(!overlayShown(ov, since + 120000));
  assert.ok(overlayShown({ ...ov, hide_when_done: false }, since + 999999));
  assert.ok(overlayShown({ hide_when_done: true, since_ms: since, items: [{ type: 'text' }] }, since + 1e9));
});

test('only countdowns and clocks need the one-second tick', () => {
  assert.ok(!needsTick([{ type: 'text' }, { type: 'image' }, { type: 'ticker' }]));
  assert.ok(needsTick([{ type: 'text' }, { type: 'clock' }]));
  assert.ok(!needsTick(null));
});

test('ticker crossing time', () => {
  // 8% of 1920 = 153.6 px a second; (1920 + 1152) / 153.6 = 20 s.
  assert.equal(tickerSeconds(1920, 1152, 8), 20);
  assert.equal(tickerSeconds(0, 0, 8), 1, 'never zero');
  assert.equal(tickerSeconds(1920, 0, 0), tickerSeconds(1920, 0, 8), 'a missing speed is the default');
});

test('a ticker reaches through its padding, and run once it ends where it can be read', () => {
  // 1920 px box, 10 px padding each side: 1900 inside; 500 px of text; 8% of 1920 = 153.6 px/s.
  const loop = tickerRun(1900, 10, 500, 8, true);
  assert.equal(loop.from, 1910, 'starts past the right edge, padding included');
  assert.equal(loop.to, -510, 'goes until it has left past the left padding');
  assert.equal(loop.secs, Math.round((2420 / 153.6) * 100) / 100);
  const once = tickerRun(1900, 10, 500, 8, false);
  assert.equal(once.from, 1910);
  assert.equal(once.to, 0, 'short text stops at the start of the box, all of it visible');
  assert.equal(tickerRun(1900, 10, 2500, 8, false).to, -600, 'long text stops with its end at the right');
  assert.equal(tickerRun(0, 0, 0, 8, true).secs, 1, 'never zero');
});

test('the next moment a countdown or clock changes, and none once every countdown is at zero', () => {
  const since = at(9, 0);
  const cd = (duration) => ({ type: 'countdown', countdown: { mode: 'duration', duration } });
  // 10 s countdown, 2.3 s in: 8 s left (7.7 rounded up) until 9:00:03, then 7.
  assert.equal(nextChangeMs([cd(10)], since, since + 2300), since + 3000);
  assert.equal(nextChangeMs([cd(10)], since, since + 9500), since + 10000, 'the last change is at zero');
  assert.equal(nextChangeMs([cd(10)], since, since + 10000), null, 'at zero: nothing more to do');
  assert.equal(nextChangeMs([cd(10)], since, since + 60000), null);
  assert.equal(nextChangeMs([cd(10)], since, since, false), null, 'a duration that does not run down');
  // A countdown that started off the second keeps its own beat.
  assert.equal(nextChangeMs([cd(10)], since + 300, since + 1000), since + 1300);
  // Clocks: every second, or every minute without seconds.
  const clock = (seconds) => ({ type: 'clock', clock: { seconds } });
  assert.equal(nextChangeMs([clock(true)], since, since + 1200), since + 2000);
  assert.equal(nextChangeMs([clock(false)], since, since + 1200), since + 60000);
  // The earliest of several, and a finished countdown next to a clock still lets the clock run.
  assert.equal(nextChangeMs([cd(10), clock(false)], since, since + 2300), since + 3000);
  assert.equal(nextChangeMs([cd(10), clock(true)], since, since + 20500), since + 21000);
  assert.equal(nextChangeMs([{ type: 'text', text: 'x' }], since, since), null);
  // A time of day: changes until it comes, then nothing.
  const tod = { type: 'countdown', countdown: { mode: 'time', time: '9:10' } };
  assert.equal(nextChangeMs([tod], since, at(9, 9, 59) + 200), at(9, 10));
  assert.equal(nextChangeMs([tod], since, at(9, 10)), null);
});

test('rgba from hex and opacity', () => {
  assert.equal(rgba('#000', 0.5), 'rgba(0, 0, 0, 0.5)');
  assert.equal(rgba('#ff8000', 1), 'rgba(255, 128, 0, 1)');
  assert.equal(rgba('#ffffff80', 1), 'rgba(255, 255, 255, 0.502)');
  assert.equal(rgba('red', 1), 'transparent');
});

test('item box style is built from checked values only', () => {
  const s = itemBoxStyle({ x: 10, y: 20, w: 30, h: 10, style: { font_size: 10, color: '#fff;x', background_opacity: 0.5, background: '#000', radius: 2, align: 'left' } });
  assert.match(s, /left: 10%/);
  assert.match(s, /font-size: 108px/);
  assert.match(s, /color: #ffffff/, 'an invalid colour is the default');
  assert.match(s, /background: rgba\(0, 0, 0, 0.5\)/);
  assert.match(s, /border-radius: 21.6px/);
  assert.match(s, /justify-content: flex-start/);
  assert.doesNotMatch(s, /opacity: 1\b/);
  assert.doesNotMatch(itemBoxStyle({ style: {} }), /background:/, 'no background box when it is fully transparent');
});

test('picture widths come from the server cache sizes', () => {
  assert.equal(imageWidthFor(10), 320);
  assert.equal(imageWidthFor(30), 640);
  assert.equal(imageWidthFor(100), 1920);
  assert.equal(imageWidthFor(100, 2), 1920);
});

test('slide items belong to a song verse or a custom slide', () => {
  const song = { kind: 'song', source_id: 336, slides: [{ openlp_key: 'v1' }, { openlp_key: 'C1' }, { openlp_key: null }] };
  assert.deepEqual(slideRefFor(song, 0), { song_id: 336, key: 'v1' });
  assert.deepEqual(slideRefFor(song, 1), { song_id: 336, key: 'c1' });
  assert.equal(slideRefFor(song, 2), null);
  assert.equal(slideRefFor(song, 9), null);
  assert.equal(slideRefFor({ ...song, source_id: null }, 0), null, 'not in the library');
  const custom = { kind: 'custom', source_id: 12, slides: [{}, {}] };
  assert.deepEqual(slideRefFor(custom, 1), { custom_id: 12, index: 1 });
  assert.equal(slideRefFor({ kind: 'bible', source_id: 1, slides: [{}] }, 0), null);
  assert.equal(slideRefKey(slideRefFor(song, 0)), 'song:336:v1');
  assert.equal(slideRefKey(slideRefFor(custom, 1)), 'custom:12:1');
  const keys = indexKeys({ songs: { 336: ['v1', 'c1'] }, custom: { 12: ['1'] } });
  assert.ok(keys.has('song:336:v1') && keys.has('custom:12:1') && !keys.has('song:336:v2'));
});

test('editor strings: Bulgarian for every English string, and registered', () => {
  const en = Object.keys(EDITOR_STRINGS.en).sort();
  assert.deepEqual(Object.keys(EDITOR_STRINGS.bg).sort(), en);
  for (const k of en) {
    assert.ok(EDITOR_STRINGS.bg[k].trim(), k);
    assert.equal(tr('bg', k), EDITOR_STRINGS.bg[k], `${k} reaches tr()`);
  }
});
