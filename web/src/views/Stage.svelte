<script>
  import { onMount } from 'svelte';
  import { snapshot, connected } from '../lib/ws.js';
  import { parseChordLine } from '../lib/chords.js';
  import { renderOpenLpTags, stripOpenLpTags } from '../lib/formatTags.js';
  import { tr } from '../lib/i18n.js';

  let now = $state(new Date());

  onMount(() => {
    const id = setInterval(() => {
      now = new Date();
    }, 250);
    return () => clearInterval(id);
  });

  let layers = $derived($snapshot?.layers);
  let stage = $derived($snapshot?.stage);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let currentSlide = $derived(item?.slides?.[slideIdx] ?? null);
  let nextSlide = $derived(item?.slides?.[slideIdx + 1] ?? null);
  let mask = $derived(layers?.mask || 'normal');
  let allCaps = $derived($snapshot?.all_caps ?? false);
  let lang = $derived($snapshot?.settings?.language || 'en');
  const t = (key) => tr(lang, key);

  let clockStr = $derived(
    now.toLocaleTimeString('bg-BG', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  );

  let timerInfo = $derived.by(() => {
    if (!stage?.timer_target) return null;
    const target = Date.parse(stage.timer_target);
    if (Number.isNaN(target)) return null;
    const diffSec = Math.floor((target - now.getTime()) / 1000);
    const over = diffSec < 0;
    const abs = Math.abs(diffSec);
    const m = Math.floor(abs / 60);
    const s = abs % 60;
    const text = `${over ? '-' : ''}${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
    const level = over ? 'over' : abs < 300 ? 'warn' : 'ok';
    return { text, level, label: stage.timer_label || t('timer') };
  });
</script>

<div class="stage-root">
  <header class="stage-header">
    <div class="title-area">
      <span class="dot" class:online={$connected}></span>
      <span class="item-title">{item?.title || t('stage_no_active')}</span>
      {#if currentSlide}
        <span class="pill">{currentSlide.tag}</span>
        <span class="counter">{slideIdx + 1} / {item.slides.length}</span>
      {/if}
      {#if mask !== 'normal'}
        <span class="mask-badge">{mask.toUpperCase()}</span>
      {/if}
    </div>
    <div class="time-area">
      {#if timerInfo}
        <div class="timer {timerInfo.level}">
          <span class="timer-label">{timerInfo.label}</span>
          <span class="timer-val">{timerInfo.text}</span>
        </div>
      {/if}
      <div class="clock">{clockStr}</div>
    </div>
  </header>

  {#if stage?.message}
    <div class="stage-message">{stage.message}</div>
  {/if}

  <main class="stage-body">
    <section class="current-box">
      <div class="box-label">{t('stage_on_screen')}</div>
      {#if currentSlide}
        {#if currentSlide.verse_ref}
          <div class="verse-ref">{currentSlide.verse_ref}</div>
        {/if}
        {#if stage?.show_chords}
          <div class="chord-lines">
            {#each currentSlide.raw_text.split('\n') as line}
              <div class="chord-line">
                {#each parseChordLine(line) as seg}
                  <span class="chord-seg">
                    <span class="chord">{seg.chord || '\u00A0'}</span>
                    <span class="lyric">{seg.text}</span>
                  </span>
                {/each}
              </div>
            {/each}
          </div>
        {:else}
          <div class="current-text" style={allCaps ? 'text-transform: uppercase;' : ''}>{@html renderOpenLpTags(currentSlide.text)}</div>
        {/if}
      {:else}
        <div class="empty">—</div>
      {/if}
    </section>

    <section class="next-box">
      <div class="box-label">{t('stage_next_slide')} {#if nextSlide}({nextSlide.tag}){/if}</div>
      {#if nextSlide}
        <div class="next-text" style={allCaps ? 'text-transform: uppercase;' : ''}>{stripOpenLpTags(nextSlide.text)}</div>
      {:else}
        <div class="empty">{t('stage_end_item')}</div>
      {/if}
    </section>
  </main>
</div>

<style>
  .stage-root {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: #05070b;
    color: #f8fafc;
    padding: 2vh 2.5vw;
    gap: 2vh;
  }

  .stage-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    border-bottom: 1px solid #1e293b;
    padding-bottom: 1.4vh;
  }

  .title-area {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 1.5rem;
    font-weight: 700;
  }

  .dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: #ef4444;
  }
  .dot.online {
    background: #10b981;
  }

  .pill {
    background: #2563eb;
    padding: 2px 10px;
    border-radius: 6px;
    font-size: 1rem;
  }

  .counter {
    color: #94a3b8;
    font-size: 1.1rem;
    font-weight: 500;
  }

  .mask-badge {
    background: #dc2626;
    padding: 2px 10px;
    border-radius: 6px;
    font-size: 0.9rem;
  }

  .time-area {
    display: flex;
    align-items: center;
    gap: 24px;
  }

  .clock {
    font-size: 2.6rem;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: #e2e8f0;
  }

  .timer {
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 6px 14px;
    border-radius: 10px;
    background: #0f172a;
    border: 1px solid #334155;
  }
  .timer.warn {
    border-color: #f59e0b;
    color: #fbbf24;
  }
  .timer.over {
    border-color: #ef4444;
    background: #450a0a;
    color: #fca5a5;
  }
  .timer-label {
    font-size: 0.95rem;
    text-transform: uppercase;
    opacity: 0.8;
  }
  .timer-val {
    font-size: 2.2rem;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .stage-message {
    background: #f59e0b;
    color: #0b0e14;
    font-size: 2rem;
    font-weight: 800;
    padding: 12px 20px;
    border-radius: 10px;
    text-align: center;
  }

  .stage-body {
    flex: 1;
    display: grid;
    grid-template-rows: 2fr 1fr;
    gap: 2vh;
    min-height: 0;
  }

  .current-box,
  .next-box {
    background: #0d121d;
    border: 1px solid #1e293b;
    border-radius: 14px;
    padding: 2.2vh 2.5vw;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .current-box {
    border-color: #3b82f6;
  }

  .box-label {
    font-size: 0.9rem;
    letter-spacing: 0.1em;
    font-weight: 700;
    color: #64748b;
    margin-bottom: 1.2vh;
  }

  .verse-ref {
    color: #60a5fa;
    font-size: 1.8vw;
    font-weight: 700;
    margin-bottom: 0.8vh;
  }

  .current-text {
    font-size: 3.6vw;
    font-weight: 700;
    line-height: 1.32;
    white-space: pre-wrap;
    color: #ffffff;
  }

  .chord-lines {
    display: flex;
    flex-direction: column;
    gap: 1.2vh;
  }

  .chord-line {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
  }

  .chord-seg {
    display: inline-flex;
    flex-direction: column;
  }

  .chord {
    color: #fbbf24;
    font-size: 1.9vw;
    font-weight: 800;
    line-height: 1.1;
  }

  .lyric {
    font-size: 2.9vw;
    font-weight: 700;
    white-space: pre;
  }

  .next-text {
    font-size: 2.2vw;
    font-weight: 600;
    line-height: 1.35;
    white-space: pre-wrap;
    color: #94a3b8;
  }

  .empty {
    color: #475569;
    font-size: 1.8rem;
  }
</style>
