<script>
  // Positioned items (text, countdown, clock, picture, ticker) on SlideCanvas's 1920x1080
  // stage: an overlay's items, or a slide's. Kept light for the projector laptop: plain boxes,
  // no shadows or filters, one timer that wakes only when a countdown's or clock's text
  // changes (and not at all once every countdown is at zero), and pictures fetched from the
  // server already scaled to the size they are drawn at.
  import { onDestroy, untrack } from 'svelte';
  import { pictureUrl } from '../lib/api.js';
  import { clockText, countdownText, imageWidthFor, itemBoxStyle, nextChangeMs, overlayShown } from '../lib/layoutItems.js';
  import TickerItem from './TickerItem.svelte';

  let {
    items = [],
    /** When the items were shown (server clock, ms): durations count from here. Null: now. */
    since = null,
    /** Server clock minus this page's clock (ms), from the state snapshot. */
    offset = 0,
    /** The stage's scale on screen (for picture sizes). */
    scale = 1,
    /** An overlay that hides itself when its countdown ends. */
    hideWhenDone = false,
    z = 3
  } = $props();

  // The offset moves a little with every state snapshot; it is read when a tick runs, and
  // never restarts the timer.
  const serverNow = () => Date.now() + (untrack(() => offset) || 0);
  let now = $state(serverNow());
  // No start given (Preview, the editor): a duration shows in full and doesn't run down.
  let start = $derived(since || now);

  // What the timer depends on. A snapshot brings new item objects every time; only a change
  // to a countdown or clock (or to when the items were shown) reschedules.
  let timing = $derived.by(() => {
    let key = `${since ?? ''}`;
    for (const it of items || []) {
      if (it?.type === 'countdown') {
        const c = it.countdown || {};
        key += `|c:${c.mode}:${c.time}:${c.duration}`;
      } else if (it?.type === 'clock') {
        key += `|k:${it.clock?.seconds ? 1 : 0}`;
      }
    }
    return key;
  });

  // One timer for the whole layer, woken at the next moment some text changes.
  let timer = null;
  function tickNow() {
    clearTimeout(timer);
    timer = null;
    const t = serverNow();
    now = t;
    const next = nextChangeMs(items, since || t, t, since != null);
    // At most a minute ahead, so a clock change or a laptop waking from sleep is caught.
    if (next != null) timer = setTimeout(tickNow, Math.min(60000, next - t) + 5);
  }
  $effect(() => {
    void timing;
    untrack(tickNow);
    return () => {
      clearTimeout(timer);
      timer = null;
    };
  });
  onDestroy(() => clearTimeout(timer));

  let shown = $derived(!hideWhenDone || overlayShown({ hide_when_done: true, since_ms: start, items }, now));
  const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;

  function textOf(it, t) {
    if (it.type === 'countdown') return countdownText(it, start, t);
    if (it.type === 'clock') return clockText(it, t);
    return it.text ?? '';
  }
</script>

{#if shown && items?.length}
  <div class="ow-items" style="z-index: {z};">
    {#each items as it (it.id)}
      {#if it.type === 'image'}
        {#if it.image?.path}
          <div class="ow-item" style={itemBoxStyle(it)}>
            <img
              src={pictureUrl(it.image.path, imageWidthFor(it.w, scale * dpr))}
              alt=""
              draggable="false"
              style="object-fit: {it.image.fit === 'cover' ? 'cover' : 'contain'};"
            />
          </div>
        {/if}
      {:else if it.type === 'ticker'}
        <TickerItem item={it} />
      {:else}
        {@const text = textOf(it, now)}
        {#if text != null && text !== ''}
          <div class="ow-item" class:ow-num={it.type !== 'text'} style={itemBoxStyle(it)}>
            <span class="ow-text">{text}</span>
          </div>
        {/if}
      {/if}
    {/each}
  </div>
{/if}

<style>
  .ow-items {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
  }
  .ow-item {
    position: absolute;
    display: flex;
    align-items: center;
    overflow: hidden;
    box-sizing: border-box;
    line-height: 1.15;
  }
  .ow-text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-width: 100%;
  }
  /* Countdowns and clocks: digits of one width, so the text doesn't jiggle every second. */
  .ow-num {
    font-variant-numeric: tabular-nums;
  }
  .ow-item img {
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
