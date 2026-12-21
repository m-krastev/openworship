import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  planDay,
  isYmd,
  todayYmd,
  shiftMonth,
  nearestPlan,
  mergePlans,
  filterPlans,
  planDateLabel,
  monthLabel,
  planName
} from './pcoBrowse.js';

const plan = (id, day, title = '', series = '') => ({
  id,
  title,
  series_title: series,
  dates: day,
  sort_date: `${day}T10:00:00Z`,
  items_count: 6,
  past: true
});
// The real account's December 2025.
const dec2025 = [plan('1', '2025-12-07'), plan('2', '2025-12-14'), plan('3', '2025-12-21'), plan('4', '2025-12-28')];

test('plan days and dates', () => {
  assert.equal(planDay(plan('1', '2025-12-07')), '2025-12-07');
  assert.equal(planDay({ sort_date: '' }), '');
  assert.equal(planDay({ sort_date: 'soon' }), '');
  assert.ok(isYmd('2024-02-29'));
  assert.ok(!isYmd('2025-02-29'));
  assert.ok(!isYmd('2025-12-1'));
  assert.ok(!isYmd(''));
  assert.equal(todayYmd(new Date(2026, 11, 21, 23, 59)), '2026-12-21');
});

test('months shift across years', () => {
  assert.equal(shiftMonth('2025-12', 1), '2026-01');
  assert.equal(shiftMonth('2026-01', -1), '2025-12');
  assert.equal(shiftMonth('2025-06', -18), '2023-12');
  assert.equal(shiftMonth('2025-12', 0), '2025-12');
});

test('nearest plan to a day', () => {
  // No service on Christmas Eve: the 21st is nearer than the 28th.
  const n = nearestPlan(dec2025, '2025-12-24');
  assert.equal(n.plan.id, '3');
  assert.equal(n.exact, false);
  assert.equal(n.days, 3);
  assert.deepEqual(nearestPlan(dec2025, '2025-12-14'), { plan: dec2025[1], days: 0, exact: true });
  // A tie goes to the earlier service.
  assert.equal(nearestPlan(dec2025, '2025-12-10').plan.id, '1');
  assert.equal(nearestPlan(dec2025, '2025-12-31').plan.id, '4');
  assert.equal(nearestPlan([], '2025-12-24'), null);
});

test('merging pages keeps each plan once', () => {
  const a = [plan('1', '2025-12-07'), plan('2', '2025-12-14')];
  const b = [plan('2', '2025-12-14'), plan('3', '2025-12-21'), plan('3', '2025-12-21')];
  assert.deepEqual(mergePlans(a, b).map((p) => p.id), ['1', '2', '3']);
});

test('filtering by title, series and day', () => {
  const list = [plan('1', '2026-04-05', 'ЦВЕТНИЦА', 'ВЕЛИКДЕН'), plan('2', '2026-04-12', 'ВЕЛИКДЕН', 'ВЕЛИКДЕН'), plan('3', '2025-12-24', 'Бъдни вечер')];
  assert.deepEqual(filterPlans(list, 'цветница').map((p) => p.id), ['1']);
  assert.deepEqual(filterPlans(list, 'великден').map((p) => p.id), ['1', '2']);
  assert.deepEqual(filterPlans(list, '24.12').map((p) => p.id), ['3']);
  assert.deepEqual(filterPlans(list, '5.4.2026').map((p) => p.id), ['1']);
  assert.deepEqual(filterPlans(list, '2026-04').map((p) => p.id), ['1', '2']);
  assert.deepEqual(filterPlans(list, '  ').map((p) => p.id), ['1', '2', '3']);
  assert.deepEqual(filterPlans(list, 'великден 12').map((p) => p.id), ['2']);
  // Words of the shown date label count too.
  assert.deepEqual(filterPlans(list, 'april', (p) => planDateLabel(p, 'en-US')).map((p) => p.id), ['1', '2']);
});

test('labels', () => {
  assert.equal(planDateLabel(plan('1', '2026-04-05'), 'en-US'), 'Sun, April 5, 2026');
  assert.match(planDateLabel(plan('1', '2026-04-05'), 'bg-BG'), /5 април 2026/);
  assert.equal(planDateLabel({ dates: 'December 7, 2025', sort_date: '' }, 'en-US'), 'December 7, 2025');
  assert.equal(monthLabel('2025-12', 'en-US'), 'December 2025');
  assert.match(monthLabel('2025-12', 'bg-BG'), /декември 2025/);
  assert.equal(planName(plan('1', '2026-04-05', 'ЦВЕТНИЦА', 'ВЕЛИКДЕН')), 'ЦВЕТНИЦА · ВЕЛИКДЕН');
  assert.equal(planName(plan('1', '2026-04-12', 'ВЕЛИКДЕН', 'ВЕЛИКДЕН')), 'ВЕЛИКДЕН');
  assert.equal(planName(plan('1', '2026-04-12', '', 'Неделя')), 'Неделя');
  assert.equal(planName(plan('1', '2026-04-12')), '');
});
