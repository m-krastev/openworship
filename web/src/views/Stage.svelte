<script>
  import { timerRunning, timerView } from '../lib/timers.js';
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
  import { languageTag, startLanguage } from '../lib/locales.js';
  import { capsForItem } from '../lib/caps.js';
  import { comboFromEvent } from '../lib/shortcuts.js';

  /** /chords is /stage opened in chords mode (the link for musicians). */
  let { chordsPage = false } = $props();

  let now = $state(new Date());
  // A landscape tablet or TV: the song in two columns, each scrolling on its own.
  const TWO_COLS = '(min-width: 1100px) and (orientation: landscape)';
  let twoCols = $state(typeof matchMedia === 'function' && matchMedia(TWO_COLS).matches);

  // How src/screens.rs tells its window from the console's.
  $effect(() => {
    document.title = 'OpenWorship Stage';
  });

  onMount(() => {
    const mq = matchMedia(TWO_COLS);
    const onMq = () => (twoCols = mq.matches);
    mq.addEventListener('change', onMq);
    const onKey = (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.target?.closest?.('input, textarea, select')) return;
      // Letters by the key's place on a Bulgarian (Cyrillic) layout, as in the console.
      const k = comboFromEvent(e)?.replace(/^Shift\+/, '');
      if (!showChords) {
        if (k === 'C') {
          setMode('chords');
          e.preventDefault();
        }
        return;
      }
      if (k === '+' || k === '=') shift(1);
      else if (k === '-' || k === '_') shift(-1);
      else if (k === '0') resetKey();
      else if (k === 'S') setView(view === 'song' ? 'slide' : 'song');
      else if (k === 'C') setMode('lyrics');
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      mq.removeEventListener('change', onMq);
    };
  });

  // Each device keeps its own key per song and its own view, like OpenLP's
  // chords page: a guitarist transposing on a tablet changes nobody else's.
  const TRANSPOSE_KEY = 'ow.chords.transpose';
  const VIEW_KEY = 'ow.stage.chordView';
  // Lyrics or chords, chosen on this device for /stage. Without a choice (or
  // after "Auto") it follows the console's "Chords" switch (a TV with no
  // keyboard can't choose). /chords is chords by its address and saves nothing,
  // so opening it once does not change what /stage shows on this device.
  const MODE_KEY = 'ow.stage.mode';
  // Whole-song view: scroll to the slide on screen (default), or leave the scrolling to the
  // musician ('off'), per device.
  const FOLLOW_KEY = 'ow.stage.follow';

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
      if (v == null) localStorage.removeItem(name);
      else localStorage.setItem(name, v);
    } catch {}
  }

  /** 'lyrics', 'chords', or null = follow the console. */
  // svelte-ignore state_referenced_locally
  let mode = $state(chordsPage ? 'chords' : loadChoice(MODE_KEY, ['lyrics', 'chords']));
  // A device that picked chords is a musician's: the whole song by default.
  // One that follows the console keeps the big current/next boxes.
  let viewChoice = $state(loadChoice(VIEW_KEY, ['slide', 'song']));
  let view = $derived(viewChoice ?? (mode === 'chords' ? 'song' : 'slide'));

  let follow = $state(loadChoice(FOLLOW_KEY, ['off']) !== 'off');
  function toggleFollow() {
    follow = !follow;
    saveChoice(FOLLOW_KEY, follow ? null : 'off');
  }

  function setMode(m) {
    mode = m;
    if (!chordsPage) saveChoice(MODE_KEY, m);
  }

  function setView(v) {
    viewChoice = v;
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
  // A presentation's page is a picture, without text for the stage: its speaker notes take the
  // whole room (Settings > "Show speaker notes"; the server leaves them out if not logged in).
  let speakerNote = $derived($snapshot?.team_notes?.speaker || '');
  let nextSlide = $derived(item?.slides?.[slideIdx + 1] ?? null);
  let mask = $derived(layers?.mask || 'normal');
  let allCaps = $derived(capsForItem($snapshot?.all_caps ?? false, item));
  let lang = $derived($snapshot?.settings?.language || startLanguage());
  const t = (key) => tr(lang, key);

  let showChords = $derived(mode ? mode === 'chords' : !!stage?.show_chords);
  let rawTexts = $derived((item?.slides || []).map((s) => s.raw_text || ''));
  let chordSetting = $derived($snapshot?.settings?.chord_notation || 'english');
  let notation = $derived(chordSetting === 'english' && usesGermanNotation(rawTexts) ? 'german' : chordSetting);
  let key = $derived(songKey(rawTexts, notation));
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
    return transposeText(raw || '', steps, key, notation)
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
  // Rows of one part (a verse over two slides) form a group that is never split
  // between the two columns.
  let sheet = $derived.by(() => {
    const slides = item?.slides || [];
    const first = new Map();
    const rows = [];
    let section = -1;
    let pos = 0;
    slides.forEach((slide, i) => {
      const body = (slide.raw_text || '').trim();
      const repeatOf = body && first.has(body) ? first.get(body) : null;
      if (body && repeatOf === null) first.set(body, i);
      if (repeatOf !== null) {
        const last = rows[rows.length - 1];
        if (last?.repeat && last.slide.tag === slide.tag) {
          last.members.push(i);
          last.sources.push(repeatOf);
          return;
        }
        // `sources[k]` is the slide that members[k] repeats.
        rows.push({ i, slide, repeat: true, members: [i], sources: [repeatOf] });
        return;
      }
      const prev = slides[i - 1];
      const showTag = i === 0 || prev.tag !== slide.tag || rows[rows.length - 1]?.repeat;
      if (showTag) {
        section += 1;
        pos = 0;
      } else pos += 1;
      let chordsFrom = null;
      if (hasChords && body && !rawHasChord(body)) {
        const src = rows.find(
          (r) => !r.repeat && r.chorded && r.slide.section_type === slide.section_type && r.slide.tag !== slide.tag
        );
        // The second slide of V2 plays like the second slide of V1.
        if (src) chordsFrom = rows.find((r) => !r.repeat && r.section === src.section && r.pos === pos) ?? src;
      }
      const above = rows[rows.length - 1];
      // Say "chords as V1" once per part, not again on its next slides.
      const showBorrow =
        !!chordsFrom && (showTag || !above?.chordsFrom || above.chordsFrom.section !== chordsFrom.section);
      rows.push({ i, slide, repeat: false, members: [i], section, pos, showTag, chorded: rawHasChord(body), chordsFrom, showBorrow });
    });
    return rows;
  });
  let rowOf = $derived.by(() => {
    const m = new Map();
    for (const r of sheet) for (const i of r.members) m.set(i, r);
    return m;
  });
  let currentRow = $derived(rowOf.get(slideIdx) ?? null);
  /** For a repeat line: the slide it repeats that is being sung now. */
  let currentSource = $derived(
    currentRow?.repeat ? currentRow.sources[Math.max(0, currentRow.members.indexOf(slideIdx))] : null
  );
  /** Rows to outline besides the current one: the slide it repeats, or its chord source. */
  let echoes = $derived.by(() => {
    const set = new Set();
    if (!currentRow) return set;
    if (currentRow.repeat) {
      set.add(currentSource);
      // the repeated chorus may itself borrow its chords
      const src = rowOf.get(currentSource)?.chordsFrom;
      if (src) set.add(src.i);
    } else if (currentRow.chordsFrom) set.add(currentRow.chordsFrom.i);
    return set;
  });
  let playing = $derived(currentRow ? (currentRow.repeat ? currentSource : currentRow.i) : 0);

  /** Rough height of a group in lines, to balance the two columns. */
  function groupWeight(rows) {
    let w = 0;
    for (const r of rows) {
      if (r.repeat) {
        w += 1.4;
        continue;
      }
      w += r.showTag || r.showBorrow ? 1.6 : 0.4;
      for (const line of (r.slide.raw_text || '').split('\n')) w += rawHasChord(line) ? 1.6 : line.trim() ? 1 : 0.5;
    }
    return w;
  }
  let groups = $derived.by(() => {
    const out = [];
    for (const r of sheet) {
      const last = out[out.length - 1];
      if (!r.repeat && !r.showTag && last && !last.repeat) last.rows.push(r);
      else out.push({ key: r.i, repeat: r.repeat, rows: [r] });
    }
    return out;
  });
  // Two columns split between parts, as even as the parts allow.
  let columns = $derived.by(() => {
    if (!twoCols || groups.length < 2) return [groups];
    const w = groups.map((g) => groupWeight(g.rows));
    const total = w.reduce((a, b) => a + b, 0);
    let best = 1;
    let bestMax = Infinity;
    let left = 0;
    for (let k = 1; k < groups.length; k++) {
      left += w[k - 1];
      const m = Math.max(left, total - left);
      if (m < bestMax) {
        bestMax = m;
        best = k;
      }
    }
    return [groups.slice(0, best), groups.slice(best)];
  });

  let sheetEl = $state(null);
  $effect(() => {
    // Keep the slide being played (or the one it repeats) in view, in its own
    // column: the other column stays where it is.
    const target = playing;
    void item?.id;
    void columns;
    if (!follow || view !== 'song' || !showChords || !sheetEl) return;
    const el = sheetEl.querySelector(`[data-i="${target}"]`);
    const col = el?.closest('.sheet-col');
    if (!el || !col) return;
    // Scroll only when it is not wholly in view, and only as far as needed: a
    // song that fits stays still, and the part before stays on screen if it can.
    const box = col.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const h = col.clientHeight;
    if (r.top >= box.top && r.bottom <= box.top + h) return;
    const toTop = r.top - box.top - h * 0.12; // its top near the top
    // Below: bring it up with a little of what follows, never past `toTop`.
    const delta = r.top < box.top ? toTop : Math.min(toTop, r.bottom - box.top - h * 0.9);
    col.scrollTo({ top: Math.max(0, col.scrollTop + delta), behavior: 'smooth' });
  });

  /**
   * Shrinks a box's text until it fits (attachment): from its CSS size down to 30% of it (or
   * data-fit-min, for a box that scrolls from there). A phone held sideways has room for three
   * lines at the CSS size, a slide has four. Runs again when the
   * slide, the mode or the key changes (the arguments) and when the box changes size.
   */
  function fitText(...deps) {
    void deps;
    return (node) => {
      let raf = 0;
      node.scrollTop = 0;
      const fits = () => node.scrollHeight <= node.clientHeight + 1 && node.scrollWidth <= node.clientWidth + 1;
      const run = () => {
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(() => {
          node.style.fontSize = '';
          if (!node.clientHeight || fits()) return;
          const base = parseFloat(getComputedStyle(node).fontSize) || 16;
          let lo = base * (Number(node.dataset.fitMin) || 0.3);
          let hi = base;
          for (let k = 0; k < 7; k++) {
            const mid = (lo + hi) / 2;
            node.style.fontSize = `${mid}px`;
            if (fits()) lo = mid;
            else hi = mid;
          }
          node.style.fontSize = `${lo}px`;
        });
      };
      const ro = new ResizeObserver(run);
      ro.observe(node.parentElement || node);
      run();
      document.fonts?.ready.then(run);
      return () => {
        cancelAnimationFrame(raf);
        ro.disconnect();
      };
    };
  }

  // Settings > "Show the clock on the stage monitor" (off by default). The page ticks only while
  // the clock or a countdown is shown.
  let showClock = $derived(!!$snapshot?.settings?.stage_show_clock);
  $effect(() => {
    if (!showClock && !timerRunning(stage)) return;
    now = new Date();
    const id = setInterval(() => (now = new Date()), 250);
    return () => clearInterval(id);
  });

  let clockStr = $derived(
    now.toLocaleTimeString(languageTag(lang), { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  );

  // Countdown, countdown to a time of day, or elapsed (lib/timers.js): amber from 5 minutes
  // left, red at 0:00. Only here, never on the projector.
  let timerInfo = $derived.by(() => {
    const v = timerView(stage, now.getTime());
    return v && { ...v, label: stage.timer_label || t('timer') };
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
        <span class="mask-badge">{t(`mask_${mask}`).toLocaleUpperCase(languageTag(lang))}</span>
      {/if}
    </div>
    <div class="chord-tools">
      <div class="view-switch" role="group" aria-label={t('stage_mode')}>
        <button class="tool" class:active={!mode} aria-pressed={!mode} title={t('stage_mode_auto_hint')} onclick={() => setMode(null)}>{t('stage_mode_auto')}</button>
        <button class="tool" class:active={mode === 'lyrics'} class:follows={!mode && !showChords} aria-pressed={mode === 'lyrics'} onclick={() => setMode('lyrics')}>{t('stage_mode_lyrics')}</button>
        <button class="tool" class:active={mode === 'chords'} class:follows={!mode && showChords} aria-pressed={mode === 'chords'} onclick={() => setMode('chords')}>{t('chords')}</button>
      </div>
      {#if showChords}
        {#if hasChords}
          <div class="transpose" role="group" aria-label={t('chords_transpose')}>
            <button class="tool" onclick={() => shift(-1)} title={t('chords_down')} aria-label={t('chords_down')}>−</button>
            <span class="key" title={t('chords_key_hint')}>
              <span class="key-name">{keyName(key, steps, notation) || '—'}</span>
              {#if steps}<span class="key-steps">{stepsLabel}</span>{/if}
            </span>
            <button class="tool" onclick={() => shift(1)} title={t('chords_up')} aria-label={t('chords_up')}>+</button>
            {#if steps}
              <button class="tool reset" onclick={resetKey} title={t('chords_original')}>
                {t('chords_original_short')} {keyName(key, 0, notation)}
              </button>
            {/if}
          </div>
        {/if}
        <div class="view-switch" role="group" aria-label={t('chords_view')}>
          <button class="tool" class:active={view === 'slide'} aria-pressed={view === 'slide'} onclick={() => setView('slide')}>{t('chords_view_slide')}</button>
          <button class="tool" class:active={view === 'song'} aria-pressed={view === 'song'} onclick={() => setView('song')}>{t('chords_view_song')}</button>
          {#if view === 'song'}
            <button class="tool follow" class:active={follow} aria-pressed={follow} title={t('stage_follow_hint')} onclick={toggleFollow}>{t('stage_follow')}</button>
          {/if}
        </div>
      {/if}
    </div>
    <div class="time-area">
      {#if timerInfo}
        <div class="timer {timerInfo.level}" data-timer-level={timerInfo.level}>
          <span class="timer-label">{timerInfo.label}</span>
          <span class="timer-val">{timerInfo.text}</span>
        </div>
      {/if}
      {#if showClock}<div class="clock">{clockStr}</div>{/if}
    </div>
  </header>

  {#if stage?.message}
    <div class="stage-message">{stage.message}</div>
  {/if}

  {#snippet chordBlock(raw, cls)}
    <div class="chord-lines {cls}" {@attach cls === 'small' ? null : fitText(raw, steps, notation, cls)}>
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

  {#if speakerNote}
    <main class="stage-body one">
      <section class="current-box">
        <div class="box-label">{t('stage_speaker_notes')}</div>
        <div class="current-text fit speaker" data-fit-min="0.6" {@attach fitText(speakerNote, currentNote)}>{speakerNote}</div>
        {#if currentNote}<div class="team-note">{currentNote}</div>{/if}
      </section>
    </main>
  {:else if showChords && view === 'song'}
    <main class="sheet" class:two={columns.length === 2} bind:this={sheetEl}>
      {#if !item}
        <div class="empty">—</div>
      {/if}
      {#each item ? columns : [] as col, c (c)}
        <div class="sheet-col">
          {#each col as group (group.key)}
            <div class="sheet-group">
              {#each group.rows as row (row.i)}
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
                    {#if row.showTag || row.showBorrow}
                      <div class="sheet-head">
                        {#if row.showTag}<span class="sheet-tag">{row.slide.tag}</span>{/if}
                        {#if row.showBorrow}<span class="borrow-note">{t('chords_as')} {row.chordsFrom.slide.tag}</span>{/if}
                      </div>
                    {/if}
                    {#if row.slide.verse_ref}<div class="verse-ref">{row.slide.verse_ref}</div>{/if}
                    {@render chordBlock(row.slide.raw_text, 'small')}
                    {#if liveNotes[row.i]}<div class="team-note small">{liveNotes[row.i]}</div>{/if}
                  </section>
                {/if}
              {/each}
            </div>
          {/each}
          <!-- Room to bring the last part up to the top. -->
          <div class="sheet-spacer"></div>
        </div>
      {/each}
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
            <div class="current-text fit" style={allCaps ? 'text-transform: uppercase;' : ''} {@attach fitText(currentSlide.text, allCaps)}>{@html renderOpenLpTags(currentSlide.text)}</div>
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
            <div class="next-text fit" style={allCaps ? 'text-transform: uppercase;' : ''} {@attach fitText(nextSlide.text, allCaps)}>{stripOpenLpTags(nextSlide.text)}</div>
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
    /* A grid so that a long title gives way (…) before the clock is pushed
       to a new row; the tag and counter stay right after it. */
    display: grid;
    grid-auto-flow: column;
    grid-template-columns: auto minmax(0, max-content);
    grid-auto-columns: max-content;
    justify-content: start;
    align-items: center;
    gap: 12px;
    font-size: 1.5rem;
    font-weight: 700;
    flex: 1 1 0;
    min-width: 9em;
    max-width: max-content;
  }
  .title-area > * {
    white-space: nowrap;
  }
  .item-title {
    overflow: hidden;
    text-overflow: ellipsis;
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

  .stage-body.one {
    grid-template-rows: minmax(0, 1fr);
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
  /* Sized by width, or by height on a tall (portrait) screen; fitText shrinks what doesn't fit. */
  .current-text {
    font-size: max(3.6vw, 3.4vh);
    font-weight: 700;
    line-height: 1.32;
    white-space: pre-wrap;
    color: #ffffff;
  }

  .chord-lines {
    display: flex;
    flex-direction: column;
    gap: 1.2vh;
    /* The lyric size; chords are sized from it (em), so fitText scales both at once. */
    font-size: max(2.9vw, 2.8vh);
  }
  /* Text that fitText shrinks to its box: it takes the room left under the label. */
  .fit,
  .chord-lines:not(.small) {
    flex: 1 1 0;
    min-height: 0;
    overflow: hidden;
  }

  .fit.speaker {
    font-size: max(3vw, 2.8vh);
    font-weight: 600;
    overflow-wrap: anywhere;
    overflow-y: auto;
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
    font-size: 0.66em;
    font-weight: 800;
    line-height: 1.1;
    /* two chords over a short syllable must not run together */
    padding-right: 0.3em;
  }

  .lyric {
    font-size: 1em;
    font-weight: 700;
    white-space: pre;
  }

  .next-text {
    font-size: max(2.2vw, 2.2vh);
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
    min-width: 44px;
    min-height: 42px;
    padding: 0 12px;
    border-radius: 9px;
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
  /* "Auto" is on: what the console's switch shows now. */
  .tool.follows {
    border-color: #3b82f6;
  }
  .tool.follow {
    margin-left: 6px;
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
  .chord-lines.small {
    font-size: clamp(18px, 1.85vw, 44px);
  }
  .chord-lines.small .chord {
    font-size: 0.73em;
  }
  .chord-lines.next {
    font-size: max(2vw, 2vh);
  }
  .chord-lines.next .chord {
    font-size: 0.7em;
  }
  .chord-lines.next .lyric {
    color: #94a3b8;
  }

  .sheet {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 2vw;
  }
  .sheet.two {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .sheet-col {
    min-height: 0;
    overflow-y: auto;
    scroll-behavior: smooth;
  }
  /* One part (a verse over two slides) stays together. */
  .sheet-group {
    display: flex;
    flex-direction: column;
    gap: 0.2vh;
    margin-bottom: 1.2vh;
    break-inside: avoid;
  }
  .sheet-spacer {
    height: 60vh;
  }

  .sheet-block,
  .sheet-repeat {
    border: 1px solid transparent;
    padding: 1vh 1.4vw;
    border-radius: 10px;
    background: #0b1019;
    color: #cbd5e1;
  }
  .sheet-block.continued {
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .sheet-group > :not(:last-child) {
    border-bottom-left-radius: 0;
    border-bottom-right-radius: 0;
  }
  .sheet-block.current,
  .sheet-repeat.current {
    background: #111a2e;
    border-color: #3b82f6;
    color: #fff;
  }
  .sheet-block.echo {
    border-color: #475569;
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
    .title-area {
      font-size: 1.2rem;
      gap: 8px;
    }
    .chord-tools {
      gap: 10px;
    }
    .chord-lines.small {
      font-size: 21px;
    }
    .chord-lines.small .chord {
      font-size: 0.81em;
    }
  }

  /* A phone held sideways (or any short screen): one slim header row, more room for the text. */
  @media (max-height: 560px) {
    .stage-root {
      padding: 1.2vh 2vw;
      gap: 1.2vh;
    }
    .stage-header {
      padding-bottom: 0.8vh;
      gap: 0.8vh 14px;
    }
    .title-area {
      font-size: 1.1rem;
    }
    .pill,
    .counter {
      font-size: 0.85rem;
    }
    .clock {
      font-size: 1.5rem;
    }
    .timer {
      padding: 2px 10px;
    }
    .timer-val {
      font-size: 1.3rem;
    }
    .tool {
      min-height: 36px;
      min-width: 38px;
      padding: 0 10px;
      font-size: 0.95rem;
    }
    .view-switch .tool {
      font-size: 0.9rem;
    }
    .key-name {
      font-size: 1.4rem;
    }
    .key {
      min-width: 64px;
    }
    .current-box,
    .next-box {
      padding: 1.4vh 2vw;
      border-radius: 10px;
    }
    .box-label {
      font-size: 0.72rem;
      margin-bottom: 0.6vh;
    }
    .stage-body {
      gap: 1.2vh;
    }
    .stage-message {
      font-size: 1.2rem;
      padding: 6px 14px;
    }
  }
</style>
