// The stage timer (StageState in src/model.rs): a countdown of N minutes, a countdown to a
// time of day ("finish by 11:30"), or an elapsed timer (a sermon) with an optional planned
// length. Only /stage colours it: amber from 5 minutes left, red at 0:00 and after.

/** Seconds left at which the stage timer turns amber. */
export const WARN_SECS = 5 * 60;

/** 75 -> "01:15", 3725 -> "1:02:05". */
export function formatSecs(total) {
  const s = Math.max(0, Math.floor(total));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const two = (n) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${two(m)}:${two(sec)}` : `${two(m)}:${two(sec)}`;
}

/** "10:00", "9:30" or "18:45:30" -> [h, m, s], or null. */
export function parseTimeOfDay(text) {
  const m = /^\s*(\d{1,2}):(\d{2})(?::(\d{2}))?\s*$/.exec(String(text ?? ''));
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  const s = Number(m[3] ?? 0);
  return h <= 23 && min <= 59 && s <= 59 ? [h, min, s] : null;
}

/**
 * The moment a time of day means from `now`: today, or tomorrow when today's was more than
 * 12 hours ago (the rule overlays' countdowns use, src/overlays.rs). A time a few minutes ago
 * stays today, so the timer shows it is already over instead of counting to tomorrow.
 */
export function timeOfDayTarget(text, now = new Date()) {
  const t = parseTimeOfDay(text);
  if (!t) return null;
  const d = new Date(now.getTime());
  d.setHours(t[0], t[1], t[2], 0);
  if (d.getTime() < now.getTime() - 12 * 3600 * 1000) d.setDate(d.getDate() + 1);
  return d;
}

/**
 * The stage state for a new timer. `kind`: 'minutes' (count down `minutes`), 'until' (count
 * down to the time of day `until`), 'elapsed' (count up; `minutes` > 0 is its planned length,
 * which sets the warnings). Returns null when the input doesn't make a timer.
 */
export function startTimer(stage, { kind, minutes = 0, until = '', label }, now = new Date()) {
  const base = { ...(stage || {}), timer_label: label ?? stage?.timer_label ?? '' };
  const started = now.toISOString();
  const mins = Number(minutes);
  if (kind === 'until') {
    const target = timeOfDayTarget(until, now);
    if (!target) return null;
    return { ...base, timer_target: target.toISOString(), timer_started: started, timer_count_up: false };
  }
  if (kind === 'elapsed') {
    const planned = Number.isFinite(mins) && mins > 0 ? Math.min(mins, 600) : 0;
    const target = planned ? new Date(now.getTime() + planned * 60_000).toISOString() : null;
    return { ...base, timer_target: target, timer_started: started, timer_count_up: true };
  }
  if (!Number.isFinite(mins) || mins <= 0) return null;
  const target = new Date(now.getTime() + Math.min(mins, 600) * 60_000).toISOString();
  return { ...base, timer_target: target, timer_started: started, timer_count_up: false };
}

/** The stage state with the timer stopped. */
export function stopTimer(stage) {
  return { ...(stage || {}), timer_target: null, timer_started: null, timer_count_up: false };
}

/** Is a timer running in this stage state? */
export function timerRunning(stage) {
  if (!stage) return false;
  return !!stage.timer_target || (!!stage.timer_count_up && !!stage.timer_started);
}

/**
 * What the timer shows at `nowMs`: { text, level: 'ok' | 'warn' | 'over', countUp, left }
 * or null when none runs. `left` is the whole seconds left (null without a target): amber at
 * WARN_SECS and below, red from 0. A countdown past zero shows the overtime with a minus.
 */
export function timerView(stage, nowMs = Date.now()) {
  if (!timerRunning(stage)) return null;
  const target = stage.timer_target ? Date.parse(stage.timer_target) : NaN;
  const hasTarget = Number.isFinite(target);
  const left = hasTarget ? Math.ceil((target - nowMs) / 1000) : null;
  const level = left == null ? 'ok' : left <= 0 ? 'over' : left <= WARN_SECS ? 'warn' : 'ok';
  if (stage.timer_count_up) {
    const started = Date.parse(stage.timer_started);
    if (!Number.isFinite(started)) return null;
    return { text: formatSecs((nowMs - started) / 1000), level, countUp: true, left };
  }
  if (!hasTarget) return null;
  const text = left < 0 ? `-${formatSecs(-left)}` : formatSecs(left);
  return { text, level, countUp: false, left };
}
