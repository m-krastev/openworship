<script>
  // Timers in the Stage & Props dialog: the stage timer (count down N minutes, count down to a
  // time of day, or elapsed with a planned length; only /stage shows it, amber from 5 minutes
  // left and red at 0:00), and the projector's countdown (the props layer, N minutes or to a
  // time of day). The operator's last choices are remembered on this device.
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { formatSecs, parseTimeOfDay, startTimer, stopTimer, timeOfDayTarget, timerRunning, timerView } from '../lib/timers.js';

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
  <div class="tm-kinds" role="radiogroup" aria-label={t('tm_stage_title')}>
    {#each [['minutes', 'tm_kind_minutes'], ['until', 'tm_kind_until'], ['elapsed', 'tm_kind_elapsed']] as [k, key] (k)}
      <button type="button" role="radio" class="tm-kind" class:active={kind === k} aria-checked={kind === k} onclick={() => (kind = k)}>{t(key)}</button>
    {/each}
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
    <button class="tm-btn primary" onclick={start} data-timer-start>{running ? t('tm_restart') : t('tm_start')}</button>
    <button class="tm-btn subtle" onclick={stop} disabled={!running}>{t('tm_stop')}</button>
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
    <button class="tm-btn" onclick={startCountdown}>{t('countdown')}</button>
    <button class="tm-btn subtle" onclick={stopCountdown} disabled={cdLeft == null}>{t('tm_stop')}</button>
  </div>
  <p class="tm-hint">{t('tm_display_hint')}</p>
  {#if err}<p class="tm-err" role="alert">{err}</p>{/if}
</div>

<style>
  .tm {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 4px;
  }
  .tm-read {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--muted);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 1px 8px;
  }
  .tm-read strong {
    font-size: var(--text-lg);
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .tm-read.warn {
    border-color: var(--warn);
  }
  .tm-read.warn strong {
    color: #fbbf24;
  }
  .tm-read.over {
    border-color: var(--live);
    background: var(--live-tint);
  }
  .tm-read.over strong {
    color: #fca5a5;
  }
  .tm-kinds {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    overflow: hidden;
    align-self: flex-start;
  }
  .tm-kind {
    background: transparent;
    border: none;
    border-right: 1px solid var(--border);
    color: var(--muted);
    padding: 4px 12px;
    font-size: var(--text-sm);
  }
  .tm-kind:last-child {
    border-right: none;
  }
  .tm-kind.active {
    background: var(--accent);
    color: var(--on-accent);
  }
  .tm-sub {
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .tm-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 6px;
  }
  .tm-input {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 6px 9px;
    font-size: var(--text-md);
    color: var(--text);
    outline: none;
  }
  .tm-input:focus {
    border-color: var(--accent);
  }
  .tm-num {
    width: 72px;
  }
  .tm-btn {
    background: var(--panel-2);
    border: 1px solid var(--border);
    padding: 6px 12px;
    border-radius: var(--r-sm);
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text);
  }
  .tm-btn:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--line-strong);
  }
  .tm-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .tm-btn.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .tm-btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .tm-btn.subtle {
    color: var(--muted);
  }
  .tm-field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--text-xs);
    color: var(--muted);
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
    color: var(--muted);
  }
  .tm-err {
    margin: 0;
    font-size: var(--text-sm);
    color: #f87171;
  }
</style>
