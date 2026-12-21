<script>
  import { onMount } from 'svelte';
  import { snapshot, connected } from '../lib/ws.js';
  import {
    parseChordLine,
    transposeText,
    songKey,
    keyName,
    usesGermanNotation,
    isChord
  } from '../lib/chords.js';
  import { renderOpenLpTags, stripOpenLpTags } from '../lib/formatTags.js';
  import { tr } from '../lib/i18n.js';

  /** /chords is /stage opened in chords mode (the link for musicians). */
  let { chordsPage = false } = $props();

  let now = $state(new Date());

  onMount(() => {
    const id = setInterval(() => {
      now = new Date();
    }, 250);
    const onKey = (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.target?.closest?.('input, textarea, select')) return;
      if (!showChords) {
        if (e.key === 'c' || e.key === 'C') {
          setMode('chords');
          e.preventDefault();
        }
        return;
      }
      if (e.key === '+' || e.key === '=') shift(1);
      else if (e.key === '-' || e.key === '_') shift(-1);
      else if (e.key === '0') resetKey();
      else if (e.key === 's' || e.key === 'S') setView(view === 'song' ? 'slide' : 'song');
      else if (e.key === 'c' || e.key === 'C') setMode('lyrics');
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      clearInterval(id);
      window.removeEventListener('keydown', onKey);
    };
  });

  // Each device keeps its own key per song and its own view, like OpenLP's
  // chords page: a guitarist transposing on a tablet changes nobody else's.
  const TRANSPOSE_KEY = 'ow.chords.transpose';
  const VIEW_KEY = 'ow.stage.chordView';
  // Lyrics or chords, chosen on this device. Until it chooses, it follows the
  // console's "Chords" switch (a TV with no keyboard can't choose).
  const MODE_KEY = 'ow.stage.mode';

  function loadJson(name, fallback) {
    try {
      const v = JSON.parse(localStorage.getItem(name) || 'null');
      return v && typeof v === 'object' ? v : fallback;
    } catch {
      return fallback;
    }
  }

  let transposeMap = $state(loadJson(TRANSPOSE_KEY, {}));
  function loadChoice(name, allowed) {
    try {
      const v = localStorage.getItem(name);
      return allowed.includes(v) ? v : null;
    } catch {
      return null;
    }
  }
  function saveChoice(name, v) {
    try {
      localStorage.setItem(name, v);
    } catch {}
  }

  // svelte-ignore state_referenced_locally
  let mode = $state(chordsPage ? 'chords' : loadChoice(MODE_KEY, ['lyrics', 'chords']));
  // svelte-ignore state_referenced_locally
  if (chordsPage) saveChoice(MODE_KEY, 'chords');
  // A device that picked chords is a musician's: the whole song by default.
  // One that follows the console keeps the big current/next boxes.
  let view = $state(loadChoice(VIEW_KEY, ['slide', 'song']) ?? (mode === 'chords' ? 'song' : 'slide'));

  function setMode(m) {
    mode = m;
    saveChoice(MODE_KEY, m);
  }

  function setView(v) {
    view = v;
    saveChoice(VIEW_KEY, v);
  }

  function setSteps(n) {
    if (!songId) return;
    // -5..+6: seven up reads as five down.
    let s = ((n % 12) + 12) % 12;
    if (s > 6) s -= 12;
    const next = { ...transposeMap };
    delete next[songId];
    if (s) next[songId] = s;
    const keys = Object.keys(next);
    for (const k of keys.slice(0, Math.max(0, keys.length - 300))) delete next[k];
    transposeMap = next;
    try {
      localStorage.setItem(TRANSPOSE_KEY, JSON.stringify(next));
    } catch {}
  }
  const shift = (d) => setSteps(steps + d);
  const resetKey = () => setSteps(0);

  let layers = $derived($snapshot?.layers);
  let stage = $derived($snapshot?.stage);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let currentSlide = $derived(item?.slides?.[slideIdx] ?? null);
  // Team notes ("band repeats the chorus twice"): the stage shows them, the projector never.
  let liveNotes = $derived($snapshot?.team_notes?.live ?? {});
  let currentNote = $derived(liveNotes[slideIdx] || '');
  let nextSlide = $derived(item?.slides?.[slideIdx + 1] ?? null);
  let mask = $derived(layers?.mask || 'normal');
  let allCaps = $derived($snapshot?.all_caps ?? false);
  let lang = $derived($snapshot?.settings?.language || 'en');
  const t = (key) => tr(lang, key);

  let showChords = $derived(mode ? mode === 'chords' : !!stage?.show_chords);
  let rawTexts = $derived((item?.slides || []).map((s) => s.raw_text || ''));
  let german = $derived(usesGermanNotation(rawTexts));
  let key = $derived(songKey(rawTexts, german));
  let songId = $derived(
    !item
      ? null
      : item.kind === 'song' && item.source_id != null
        ? `song:${item.source_id}`
        : `title:${item.title}`
  );
  let steps = $derived((songId && transposeMap[songId]) || 0);
  let stepsLabel = $derived(steps ? `${steps > 0 ? '+' : '−'}${Math.abs(steps)}` : '');

  const CHORD_TAG = /\[([^\]\n]*)\]/g;
  const rawHasChord = (raw) => [...(raw || '').matchAll(CHORD_TAG)].some((m) => isChord(m[1]));
  let hasChords = $derived(rawTexts.some(rawHasChord));

  /** Slide text as lines of { chord, text } segments, transposed; `chorded` if any chord. */
  function chordLines(raw) {
    return transposeText(raw || '', steps, key, german)
      .split('\n')
      .map((line) => {
        const segs = parseChordLine(line).map((seg) => ({
          chord: seg.chord,
          text: stripOpenLpTags(seg.text)
        }));
        return { segs, chorded: segs.some((x) => x.chord) };
      });
  }

  // The whole song in order. Slides that repeat earlier ones (the chorus again)
  // become one line pointing back, so the sheet stays short. A verse written
  // without chords (often only verse 1 has them) points to the verse that has.
  let sheet = $derived.by(() => {
    const slides = item?.slides || [];
    const first = new Map();
    const rows = [];
    slides.forEach((slide, i) => {
      const body = (slide.raw_text || '').trim();
      const repeatOf = body && first.has(body) ? first.get(body) : null;
      if (body && repeatOf === null) first.set(body, i);
      if (repeatOf !== null) {
        const last = rows[rows.length - 1];
        if (last?.repeat && last.slide.tag === slide.tag) {
          last.members.push(i);
          return;
        }
        rows.push({ i, slide, repeat: true, members: [i], repeatOf });
        return;
      }
      const prev = slides[i - 1];
      const showTag = i === 0 || prev.tag !== slide.tag || rows[rows.length - 1]?.repeat;
      let chordsFrom = null;
      if (hasChords && body && !rawHasChord(body)) {
        const src = rows.find(
          (r) => !r.repeat && r.chorded && r.slide.section_type === slide.section_type && r.slide.tag !== slide.tag
        );
        if (src) chordsFrom = src;
      }
      rows.push({ i, slide, repeat: false, members: [i], showTag, chorded: rawHasChord(body), chordsFrom });
    });
    return rows;
  });
  let rowOf = $derived.by(() => {
    const m = new Map();
    for (const r of sheet) for (const i of r.members) m.set(i, r);
    return m;
  });
  let currentRow = $derived(rowOf.get(slideIdx) ?? null);
  /** Rows to outline besides the current one: the verse it repeats, or its chord source. */
  let echoes = $derived.by(() => {
    const set = new Set();
    if (!currentRow) return set;
    if (currentRow.repeat) {
      set.add(currentRow.repeatOf);
      // the repeated chorus may itself borrow its chords
      const src = rowOf.get(currentRow.repeatOf)?.chordsFrom;
      if (src) set.add(src.i);
    } else if (currentRow.chordsFrom) set.add(currentRow.chordsFrom.i);
    return set;
  });
  let playing = $derived(currentRow ? (currentRow.repeat ? currentRow.repeatOf : currentRow.i) : 0);

  let sheetEl = $state(null);
  $effect(() => {
    // Keep the slide being played (or the verse it repeats) in view.
    const target = playing;
    void item?.id;
    if (view !== 'song' || !showChords || !sheetEl) return;
    const el = sheetEl.querySelector(`[data-i="${target}"]`);
    if (!el) return;
    // Scroll only when it is not comfortably in view: a song that fits stays still.
    const box = sheetEl.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const h = sheetEl.clientHeight;
    if (r.top >= box.top && r.bottom <= box.top + h * 0.9) return;
    const top = sheetEl.scrollTop + (r.top - box.top) - h * 0.12;
    sheetEl.scrollTo({ top: Math.max(0, top), behavior: 'smooth' });
  });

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
    <div class="chord-tools">
      <div class="view-switch" role="group" aria-label={t('stage_mode')}>
        <button class="tool" class:active={!showChords} aria-pressed={!showChords} onclick={() => setMode('lyrics')}>{t('stage_mode_lyrics')}</button>
        <button class="tool" class:active={showChords} aria-pressed={showChords} onclick={() => setMode('chords')}>{t('chords')}</button>
      </div>
      {#if showChords}
        {#if hasChords}
          <div class="transpose" role="group" aria-label={t('chords_transpose')}>
            <button class="tool" onclick={() => shift(-1)} title={t('chords_down')} aria-label={t('chords_down')}>−</button>
            <span class="key" title={t('chords_key_hint')}>
              <span class="key-name">{keyName(key, steps, german) || '—'}</span>
              {#if steps}<span class="key-steps">{stepsLabel}</span>{/if}
            </span>
            <button class="tool" onclick={() => shift(1)} title={t('chords_up')} aria-label={t('chords_up')}>+</button>
            {#if steps}
              <button class="tool reset" onclick={resetKey} title={t('chords_original')}>
                {t('chords_original_short')} {keyName(key, 0, german)}
              </button>
            {/if}
          </div>
        {/if}
        <div class="view-switch" role="group" aria-label={t('chords_view')}>
          <button class="tool" class:active={view === 'slide'} aria-pressed={view === 'slide'} onclick={() => setView('slide')}>{t('chords_view_slide')}</button>
          <button class="tool" class:active={view === 'song'} aria-pressed={view === 'song'} onclick={() => setView('song')}>{t('chords_view_song')}</button>
        </div>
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

  {#snippet chordBlock(raw, cls)}
    <div class="chord-lines {cls}">
      {#each chordLines(raw) as line}
        {#if line.segs.length === 0}
          <div class="chord-gap"></div>
        {:else if !line.chorded}
          <div class="plain-line lyric">{line.segs.map((x) => x.text).join('')}</div>
        {:else}
          <div class="chord-line">
            {#each line.segs as seg}
              <span class="chord-seg">
                <span class="chord">{seg.chord || '\u00A0'}</span>
                <span class="lyric">{seg.text}</span>
              </span>
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {/snippet}

  {#if showChords && view === 'song'}
    <main class="sheet" bind:this={sheetEl}>
      {#if !item}
        <div class="empty">—</div>
      {/if}
      <div class="sheet-cols">
      {#each sheet as row (row.i)}
        {#if row.repeat}
          <div class="sheet-repeat" class:current={row === currentRow} data-i={row.i}>
            <span class="sheet-tag">{row.slide.tag}</span>
            <span class="repeat-note">↻ {t('chords_repeat')}</span>
            {#if row.members.some((i) => liveNotes[i])}<span class="team-note small">{liveNotes[row.members.find((i) => liveNotes[i])]}</span>{/if}
          </div>
        {:else}
          <section
            class="sheet-block"
            class:current={row === currentRow}
            class:echo={echoes.has(row.i)}
            class:continued={!row.showTag}
            data-i={row.i}
          >
            {#if row.showTag || row.chordsFrom}
              <div class="sheet-head">
                {#if row.showTag}<span class="sheet-tag">{row.slide.tag}</span>{/if}
                {#if row.chordsFrom}<span class="borrow-note">{t('chords_as')} {row.chordsFrom.slide.tag}</span>{/if}
              </div>
            {/if}
            {#if row.slide.verse_ref}<div class="verse-ref">{row.slide.verse_ref}</div>{/if}
            {@render chordBlock(row.slide.raw_text, 'small')}
            {#if liveNotes[row.i]}<div class="team-note small">{liveNotes[row.i]}</div>{/if}
          </section>
        {/if}
      {/each}
      </div>
      <div class="sheet-spacer"></div>
    </main>
  {:else}
    <main class="stage-body">
      <section class="current-box">
        <div class="box-label">{t('stage_on_screen')}</div>
        {#if currentSlide}
          {#if currentSlide.verse_ref}
            <div class="verse-ref">{currentSlide.verse_ref}</div>
          {/if}
          {#if showChords}
            {@render chordBlock(currentSlide.raw_text, '')}
          {:else}
            <div class="current-text" style={allCaps ? 'text-transform: uppercase;' : ''}>{@html renderOpenLpTags(currentSlide.text)}</div>
          {/if}
          {#if currentNote}<div class="team-note">{currentNote}</div>{/if}
        {:else}
          <div class="empty">—</div>
        {/if}
      </section>

      <section class="next-box">
        <div class="box-label">{t('stage_next_slide')} {#if nextSlide}({nextSlide.tag}){/if}</div>
        {#if nextSlide}
          {#if showChords}
            {@render chordBlock(nextSlide.raw_text, 'next')}
          {:else}
            <div class="next-text" style={allCaps ? 'text-transform: uppercase;' : ''}>{stripOpenLpTags(nextSlide.text)}</div>
          {/if}
        {:else}
          <div class="empty">{t('stage_end_item')}</div>
        {/if}
      </section>
    </main>
  {/if}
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

  /* Team note under the slide (from the console's "Note for the team…"). */
  .team-note {
    align-self: flex-start;
    width: fit-content;
    max-width: 100%;
    margin-top: 1.4vh;
    padding: 0.5vh 1vw;
    font-size: 1.7vw;
    font-weight: 700;
    line-height: 1.3;
    color: #fcd34d;
    background: rgba(251, 191, 36, 0.12);
    border: 1px solid rgba(251, 191, 36, 0.4);
    border-radius: 8px;
  }
  .team-note.small {
    margin-top: 0.6vh;
    font-size: 1.1rem;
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

  .stage-header {
    flex-wrap: wrap;
    gap: 1.4vh 24px;
  }

  .chord-tools {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .transpose,
  .view-switch {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .tool {
    min-width: 48px;
    min-height: 48px;
    padding: 0 14px;
    border-radius: 10px;
    border: 1px solid #334155;
    background: #0f172a;
    color: #e2e8f0;
    font: inherit;
    font-size: 1.15rem;
    font-weight: 700;
    cursor: pointer;
    touch-action: manipulation;
  }
  .tool:hover {
    border-color: #64748b;
  }
  .tool:focus-visible {
    outline: 3px solid #fbbf24;
    outline-offset: 2px;
  }
  .tool.active {
    background: #1e3a8a;
    border-color: #3b82f6;
    color: #fff;
  }
  .tool.reset {
    font-size: 0.95rem;
    color: #94a3b8;
  }
  .view-switch .tool {
    font-size: 1rem;
  }

  .key {
    display: inline-flex;
    align-items: baseline;
    justify-content: center;
    gap: 6px;
    min-width: 92px;
    font-variant-numeric: tabular-nums;
  }
  .key-name {
    color: #fbbf24;
    font-size: 1.9rem;
    font-weight: 800;
  }
  .key-steps {
    color: #94a3b8;
    font-size: 1rem;
    font-weight: 700;
  }

  .chord-gap {
    height: 1.2vh;
  }

  .chord-lines.small {
    gap: 0.6vh;
  }
  .chord-lines.small .chord {
    font-size: clamp(15px, 1.35vw, 34px);
  }
  .chord-lines.small .lyric {
    font-size: clamp(18px, 1.85vw, 44px);
  }
  .chord-lines.next .chord {
    font-size: 1.4vw;
  }
  .chord-lines.next .lyric {
    font-size: 2vw;
    color: #94a3b8;
  }

  .sheet {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scroll-behavior: smooth;
  }
  .sheet-cols > * {
    margin-bottom: 1.2vh;
    break-inside: avoid;
  }
  /* Room to bring the last verse up to the top. */
  .sheet-spacer {
    height: 60vh;
  }
  /* A landscape tablet or TV: the song in two columns, most songs then fit whole. */
  @media (min-width: 1100px) and (orientation: landscape) {
    .sheet-cols {
      column-count: 2;
      column-gap: 2vw;
    }
  }

  .sheet-block,
  .sheet-repeat {
    border-left: 4px solid transparent;
    padding: 1vh 1.4vw;
    border-radius: 10px;
    background: #0b1019;
    color: #cbd5e1;
  }
  .sheet-block.continued {
    margin-top: -1vh;
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .sheet-block.current,
  .sheet-repeat.current {
    background: #111a2e;
    border-left-color: #3b82f6;
    color: #fff;
  }
  .sheet-block.echo {
    border-left-color: #64748b;
    color: #fff;
  }

  .sheet-tag {
    display: inline-block;
    font-size: 0.95rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    color: #94a3b8;
    margin-bottom: 0.6vh;
  }
  .current .sheet-tag {
    color: #93c5fd;
  }

  .sheet-repeat {
    display: flex;
    align-items: baseline;
    gap: 14px;
  }
  .sheet-repeat .sheet-tag {
    margin: 0;
  }
  .repeat-note {
    color: #64748b;
    font-size: 1.1rem;
  }
  .sheet-repeat.current .repeat-note {
    color: #cbd5e1;
  }

  .sheet-head {
    display: flex;
    align-items: baseline;
    gap: 14px;
    margin-bottom: 0.6vh;
  }
  .sheet-head .sheet-tag {
    margin: 0;
  }
  .borrow-note {
    color: #fbbf24;
    font-size: 0.95rem;
    font-weight: 700;
    opacity: 0.85;
  }
  .plain-line {
    white-space: pre-wrap;
  }

  @media (max-width: 900px) {
    .clock {
      font-size: 1.8rem;
    }
    .timer-val {
      font-size: 1.6rem;
    }
    .chord-tools {
      order: 3;
      width: 100%;
      justify-content: space-between;
    }
    .chord-lines.small .chord {
      font-size: 17px;
    }
    .chord-lines.small .lyric {
      font-size: 21px;
    }
  }
</style>
