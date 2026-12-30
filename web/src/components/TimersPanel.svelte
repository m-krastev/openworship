<script>
  // Timers in the Stage & Props dialog: the stage timer (count down N minutes, count down to a
  // time of day, or elapsed with a planned length; only /stage shows it, amber from 5 minutes
  // left and red at 0:00), and the projector's countdown (the props layer, N minutes or to a
  // time of day). The operator's last choices are remembered on this device.
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { formatSecs, parseTimeOfDay, startTimer, stopTimer, timeOfDayTarget, timerRunning, timerView } from '../lib/timers.js';
  import Button from '../lib/ui/Button.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';

  let { stage = null, props = null, lang = 'en' } = $props();
  const t = (k) => tr(lang, k);

  const KEY = 'ow.timers';
  const saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) || '{}') || {};
    } catch {
      return {};
    }
  })();
  let kind = $state(['minutes', 'until', 'elapsed'].includes(saved.kind) ? saved.kind : 'minutes');
  let minutes = $state(Number(saved.minutes) > 0 ? Number(saved.minutes) : 30);
  let planned = $state(Number(saved.planned) >= 0 ? Number(saved.planned ?? 30) : 30);
  let until = $state(parseTimeOfDay(saved.until) ? saved.until : '11:30');
  let label = $state(typeof saved.label === 'string' ? saved.label : '');
  let cdKind = $state(saved.cdKind === 'until' ? 'until' : 'minutes');
  let cdMinutes = $state(Number(saved.cdMinutes) > 0 ? Number(saved.cdMinutes) : 5);
  let cdUntil = $state(parseTimeOfDay(saved.cdUntil) ? saved.cdUntil : '10:00');
  let err = $state('');

  $effect(() => {
    const v = { kind, minutes, planned, until, label, cdKind, cdMinutes, cdUntil };
    try {
      localStorage.setItem(KEY, JSON.stringify(v));
    } catch {
      // private mode: not remembered
    }
  });

  // The readout ticks only while a timer runs and this dialog is open.
  let now = $state(Date.now());
  let running = $derived(timerRunning(stage));
  let cdTarget = $derived(props?.countdown_target ? Date.parse(props.countdown_target) : NaN);
  $effect(() => {
    if (!running && !Number.isFinite(cdTarget)) return;
    now = Date.now();
    const id = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(id);
  });
  let view = $derived(timerView(stage, now));
  let cdLeft = $derived(Number.isFinite(cdTarget) ? Math.max(0, Math.ceil((cdTarget - now) / 1000)) : null);

  async function start() {
    err = '';
    const next = startTimer(stage, { kind, minutes: kind === 'elapsed' ? planned : minutes, until, label: label.trim() || stage?.timer_label || '' });
    if (!next) {
      err = kind === 'until' ? t('tm_bad_time') : '';
      return;
    }
    await api.updateStage(next);
  }

  const stop = () => api.updateStage(stopTimer(stage));

  async function startCountdown() {
    err = '';
    let target;
    if (cdKind === 'until') {
      target = timeOfDayTarget(cdUntil);
      if (!target) {
        err = t('tm_bad_time');
        return;
      }
    } else {
      const m = Math.min(600, Math.max(1, Number(cdMinutes) || 0));
      target = new Date(Date.now() + m * 60_000);
    }
    await api.updateProps({ ...props, countdown_target: target.toISOString() });
  }

  const stopCountdown = () => api.updateProps({ ...props, countdown_target: null });
</script>

<div class="tm" data-timers>
  <div class="tm-head">
    <span class="tm-sub">{t('tm_stage_title')}</span>
    {#if view}
      <span class="tm-read {view.level}" data-stage-timer={view.level} title={t('tm_hint')}>
        {stage?.timer_label || t('timer')}
        <strong>{view.text}</strong>
      </span>
    {/if}
  </div>
  <div class="tm-kinds">
    <Segmented
      ariaLabel={t('tm_stage_title')}
      bind:value={kind}
      items={[['minutes', 'tm_kind_minutes'], ['until', 'tm_kind_until'], ['elapsed', 'tm_kind_elapsed']].map(([value, key]) => ({ value, label: t(key) }))}
    />
  </div>
  <div class="tm-row">
    {#if kind === 'minutes'}
      <label class="tm-field"><span>{t('tm_minutes')}</span><input class="tm-input tm-num" type="number" min="1" max="600" bind:value={minutes} /></label>
    {:else if kind === 'until'}
      <label class="tm-field"><span>{t('tm_until')}</span><input class="tm-input tm-time" type="time" bind:value={until} /></label>
    {:else}
      <label class="tm-field"><span>{t('tm_planned')}</span><input class="tm-input tm-num" type="number" min="0" max="600" bind:value={planned} /></label>
    {/if}
    <label class="tm-field tm-label"><span>{t('tm_label')}</span><input class="tm-input" placeholder={stage?.timer_label || t('timer')} bind:value={label} /></label>
    <Button variant="primary" size="sm" class="tm-btn primary" onclick={start} data-timer-start>{running ? t('tm_restart') : t('tm_start')}</Button>
    <Button variant="ghost" size="sm" class="tm-btn subtle" onclick={stop} disabled={!running}>{t('tm_stop')}</Button>
  </div>
  <p class="tm-hint">{t('tm_hint')}</p>

  <div class="tm-head">
    <span class="tm-sub">{t('tm_display_title')}</span>
    {#if cdLeft != null}<span class="tm-read ok"><strong>{formatSecs(cdLeft)}</strong></span>{/if}
  </div>
  <div class="tm-row">
    <select class="tm-input tm-select" bind:value={cdKind} aria-label={t('tm_display_title')}>
      <option value="minutes">{t('tm_kind_minutes')}</option>
      <option value="until">{t('tm_kind_until')}</option>
    </select>
    {#if cdKind === 'until'}
      <input class="tm-input tm-time" type="time" bind:value={cdUntil} aria-label={t('tm_until')} />
    {:else}
      <input class="tm-input tm-num" type="number" min="1" max="600" bind:value={cdMinutes} aria-label={t('tm_minutes')} />
    {/if}
    <Button variant="secondary" size="sm" class="tm-btn" onclick={startCountdown}>{t('countdown')}</Button>
    <Button variant="ghost" size="sm" class="tm-btn subtle" onclick={stopCountdown} disabled={cdLeft == null}>{t('tm_stop')}</Button>
  </div>
  <p class="tm-hint">{t('tm_display_hint')}</p>
  {#if err}<p class="tm-err" role="alert">{err}</p>{/if}
</div>

<style>
  .tm {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .tm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    margin-top: var(--sp-1);
  }
  .tm-read {
    display: inline-flex;
    align-items: baseline;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 0 var(--sp-2);
  }
  .tm-read strong {
    font-size: var(--text-lg);
    color: var(--text-1);
    font-variant-numeric: tabular-nums;
  }
  .tm-read.warn {
    border-color: var(--warn);
  }
  .tm-read.warn strong {
    color: var(--warn-text);
  }
  .tm-read.over {
    border-color: var(--live);
    background: var(--live-tint);
  }
  .tm-read.over strong {
    color: var(--live-text);
  }
  .tm-sub {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-2);
  }
  .tm-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2);
  }
  .tm-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
    outline: none;
  }
  .tm-input:focus {
    border-color: var(--accent);
  }
  .tm-num {
    width: 72px;
  }
  .tm-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .tm-label input {
    width: 150px;
  }
  .tm-time {
    width: 110px;
  }
  .tm-select {
    width: auto;
  }
  .tm-hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .tm-err {
    margin: 0;
    font-size: var(--text-md);
    color: var(--live-text);
  }
</style>
